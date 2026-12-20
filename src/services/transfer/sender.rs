use std::{
    collections::HashMap,
    io::{self, Read, Write},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use crate::{
    domain::{
        Device,
        request::{ErrorResponse, RequestError, TransferRequest},
        send::SelectedItem,
        transfer::Status,
    },
    services::requests::{self, Inbox, http},
};

mod connection;
pub(super) use connection::PooledConnection;
pub(super) use connection::{
    ensure_connection, ensure_connection_with_preference, open_parallel_stream,
};

use super::{
    batch,
    progress::ProgressWriter,
    protocol::{
        BatchUploadAck, FailureAck, HASH_BYTES, MAX_BATCH_BYTES, MAX_FILE_BYTES, SegmentFileStatus,
        TRANSFER_VERSION, TransferFailure, UploadAck,
    },
    resources::{self, BufferPool, WorkerPermit},
    retry, storage,
};

const UI_INTERVAL: Duration = Duration::from_millis(200);

pub fn send_files(
    device: &Device,
    request: &TransferRequest,
    sources: &[SelectedItem],
    inbox: &Inbox,
) -> Result<(), RequestError> {
    send_files_with_preference(device, request, sources, inbox, None)
}

pub fn send_files_with_preference(
    device: &Device,
    request: &TransferRequest,
    sources: &[SelectedItem],
    inbox: &Inbox,
    preference: Option<crate::services::transport::TransportPreference>,
) -> Result<(), RequestError> {
    let progress = ProgressWriter::new(request, inbox.clone());
    if request.items.is_empty() {
        progress.fail_incomplete(RequestError::InvalidRequest);
        return Err(RequestError::InvalidRequest);
    }
    if device.id != request.recipient_id {
        progress.fail_incomplete(RequestError::RecipientMismatch);
        return Err(RequestError::RecipientMismatch);
    }
    if !device.available {
        progress.fail_incomplete(RequestError::Unreachable);
        report_failure(device, request, RequestError::Unreachable);
        return Err(RequestError::Unreachable);
    }
    let next = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let first_error = Arc::new(Mutex::new(None));
    let progress = Arc::new(progress);
    let controller = resources::global_concurrency();
    let buffers = resources::global_buffer_pool();
    let work = Arc::new(batch::plan(&request.items));
    // Keep a stable worker-to-connection mapping for the lifetime of a transfer.
    // The adaptive limit controls both spawned workers and global concurrent work.
    let worker_count = controller
        .current_target()
        .min(resources::max_workers())
        .min(work.len());
    std::thread::scope(|scope| {
        let mut workers = Vec::with_capacity(worker_count);
        for worker_id in 0..worker_count {
            let worker_buffers = buffers.clone();
            let worker_next = next.clone();
            let worker_stop = stop.clone();
            let worker_error = first_error.clone();
            let worker_progress = progress.clone();
            let worker_work = work.clone();
            let worker = std::thread::Builder::new()
                .name(format!("dosend-send-{worker_id}"))
                .spawn_scoped(scope, move || {
                    let mut connection = None;
                    while !worker_stop.load(Ordering::Acquire) {
                        let Some(permit) = controller.acquire(&worker_stop) else {
                            break;
                        };
                        let index = worker_next.fetch_add(1, Ordering::AcqRel);
                        let Some(file_ids) = worker_work.get(index) else {
                            break;
                        };
                        let bytes = file_ids.iter().fold(0_u64, |total, id| {
                            total.saturating_add(
                                request
                                    .items
                                    .iter()
                                    .find(|item| item.id == *id)
                                    .and_then(|item| item.size_bytes)
                                    .unwrap_or(0),
                            )
                        });
                        let started = Instant::now();
                        let mut permit = Some(permit);
                        let result = retry::send_work_with_retry(
                            device,
                            request,
                            sources,
                            file_ids,
                            &worker_progress,
                            &worker_buffers,
                            &worker_stop,
                            &mut connection,
                            &mut permit,
                            preference,
                        );
                        let elapsed = started.elapsed();
                        controller.observe(bytes, elapsed, result.is_ok());
                        if result.is_ok() {
                            resources::observe_buffer_throughput(bytes, elapsed);
                        } else if let Err(error) = result {
                            worker_progress.fail_incomplete(error);
                            if let Ok(mut first) = worker_error.lock() {
                                first.get_or_insert(error);
                            }
                            worker_stop.store(true, Ordering::Release);
                        }
                    }
                });
            match worker {
                Ok(worker) => workers.push(worker),
                Err(_) => {
                    stop.store(true, Ordering::Release);
                    if let Ok(mut first) = first_error.lock() {
                        first.get_or_insert(RequestError::Busy);
                    }
                    break;
                }
            }
        }
        for worker in workers {
            if worker.join().is_err() {
                stop.store(true, Ordering::Release);
                if let Ok(mut first) = first_error.lock() {
                    first.get_or_insert(RequestError::Busy);
                }
            }
        }
    });
    let error = first_error.lock().ok().and_then(|mut error| error.take());
    if let Some(error) = error {
        progress.fail_incomplete(error);
        report_failure(device, request, error);
        return Err(error);
    }
    Ok(())
}

fn report_failure(device: &Device, request: &TransferRequest, error: RequestError) {
    let failure = TransferFailure {
        protocol_version: TRANSFER_VERSION,
        request_id: request.request_id,
        response_token: request.response_token,
        discard_session: error == RequestError::Cancelled,
    };
    let Ok(body) = serde_json::to_vec(&failure) else {
        return;
    };
    let _ = requests::client::post::<FailureAck>(device, "/v1/transfer/failure", &body);
}

// Explicit collaborators keep cancellation, progress and connection ownership visible.
#[allow(clippy::too_many_arguments)]
pub(super) fn send_work(
    device: &Device,
    request: &TransferRequest,
    sources: &[SelectedItem],
    file_ids: &[u64],
    progress: &ProgressWriter,
    buffers: &BufferPool,
    stop: &AtomicBool,
    connection: &mut Option<PooledConnection>,
    completed_segments: &HashMap<u64, SegmentFileStatus>,
    permit: &mut Option<WorkerPermit<'_>>,
) -> Result<(), RequestError> {
    if file_ids.len() < 2 {
        let file_id = *file_ids.first().ok_or(RequestError::InvalidRequest)?;
        let metadata = request
            .items
            .iter()
            .find(|item| item.id == file_id)
            .ok_or(RequestError::InvalidRequest)?;
        let source = sources
            .iter()
            .find(|item| item.id.0 == file_id)
            .ok_or(RequestError::SourceChanged)?;
        let segmentable = metadata
            .size_bytes
            .is_some_and(|size| size >= super::segments::MIN_SEGMENTED_FILE_BYTES)
            && source.source.path().is_some();
        if segmentable {
            ensure_connection(device, request, connection)?;
            let supports_segments = connection
                .as_ref()
                .is_some_and(|pooled| pooled.capabilities.supports("segmented-transfer-v1"));
            if supports_segments {
                let route = connection.take().ok_or(RequestError::Unreachable)?;
                let preference = route.preference;
                let transport = route.transport;
                let quic_port = route.quic_port;
                let network_generation = route.network_generation;
                drop(route);
                drop(permit.take());
                return super::segment_sender::send_file(
                    device,
                    request,
                    source,
                    file_id,
                    metadata.size_bytes.ok_or(RequestError::SourceChanged)?,
                    completed_segments.get(&file_id),
                    preference,
                    transport,
                    quic_port,
                    network_generation,
                    progress,
                    buffers,
                    stop,
                    resources::global_concurrency(),
                );
            }
        }
        return send_one(
            device, request, sources, file_id, progress, buffers, stop, connection,
        );
    }
    ensure_connection(device, request, connection)?;
    let caps = &connection
        .as_ref()
        .ok_or(RequestError::Unreachable)?
        .capabilities;
    let payload = file_ids.iter().try_fold(0_u64, |total, id| {
        let size = request
            .items
            .iter()
            .find(|item| item.id == *id)?
            .size_bytes?;
        total.checked_add(size)
    });
    let batch_supported = caps.supports("batch-transfer-v1")
        && caps.supports("connection-reuse-v1")
        && file_ids.len() <= caps.max_batch_files
        && payload.is_some_and(|size| size <= caps.max_batch_bytes && size <= MAX_BATCH_BYTES);
    if batch_supported {
        send_batch(
            device, request, sources, file_ids, progress, buffers, stop, connection,
        )
    } else {
        for file_id in file_ids {
            send_one(
                device, request, sources, *file_id, progress, buffers, stop, connection,
            )?;
        }
        Ok(())
    }
}

// A batch operation needs the same explicit authenticated transfer collaborators as send_one.
#[allow(clippy::too_many_arguments)]
fn send_batch(
    device: &Device,
    request: &TransferRequest,
    sources: &[SelectedItem],
    file_ids: &[u64],
    progress: &ProgressWriter,
    buffers: &BufferPool,
    stop: &AtomicBool,
    connection: &mut Option<PooledConnection>,
) -> Result<(), RequestError> {
    use std::io::Read;

    if file_ids.len() < 2 || file_ids.len() > batch::MAX_BATCH_FILES {
        return Err(RequestError::InvalidRequest);
    }
    let mut entries = Vec::with_capacity(file_ids.len());
    let mut total = 0_u64;
    for id in file_ids {
        let item = request
            .items
            .iter()
            .find(|item| item.id == *id)
            .ok_or(RequestError::InvalidRequest)?;
        let size = item.size_bytes.ok_or(RequestError::SourceChanged)?;
        if item.kind == "directory" || size > batch::SMALL_FILE_BYTES {
            return Err(RequestError::InvalidRequest);
        }
        total = total
            .checked_add(size)
            .ok_or(RequestError::InvalidRequest)?;
        entries.push((*id, size));
    }
    if total > batch::MAX_BATCH_BYTES || total > MAX_BATCH_BYTES {
        return Err(RequestError::InvalidRequest);
    }
    ensure_connection(device, request, connection)?;
    let pooled = connection.as_mut().ok_or(RequestError::Unreachable)?;
    if !pooled.capabilities.supports("batch-transfer-v1")
        || !pooled.capabilities.supports("connection-reuse-v1")
        || entries.len() > pooled.capabilities.max_batch_files
        || total > pooled.capabilities.max_batch_bytes
    {
        return Err(RequestError::UnsupportedVersion);
    }

    let framing = 6_u64
        .checked_add(
            (entries.len() as u64)
                .checked_mul(16 + HASH_BYTES)
                .ok_or(RequestError::InvalidRequest)?,
        )
        .and_then(|value| value.checked_add(total))
        .ok_or(RequestError::InvalidRequest)?;
    let stream = &mut pooled.stream;
    let header = format!(
        "PUT /v1/transfer/{}/batch HTTP/1.1\r\nHost: dosend.local\r\nContent-Type: application/octet-stream\r\nAuthorization: Bearer {}\r\nContent-Length: {framing}\r\nConnection: keep-alive\r\n\r\n",
        request.request_id, request.response_token
    );
    stream
        .write_all(header.as_bytes())
        .and_then(|_| stream.write_all(b"DSB1"))
        .and_then(|_| stream.write_all(&(entries.len() as u16).to_be_bytes()))
        .map_err(requests::client::io_error)?;

    for (file_id, size) in &entries {
        let source = sources
            .iter()
            .find(|item| item.id.0 == *file_id)
            .ok_or(RequestError::SourceChanged)?;
        let (mut reader, source_size) = storage::open_source(source).map_err(map_source_error)?;
        if source_size.is_some_and(|actual| actual != *size) {
            return Err(RequestError::SourceChanged);
        }
        let mut entry = [0_u8; 16];
        entry[..8].copy_from_slice(&file_id.to_be_bytes());
        entry[8..].copy_from_slice(&size.to_be_bytes());
        stream
            .write_all(&entry)
            .map_err(requests::client::io_error)?;
        progress.file(*file_id, 0, 0, Status::Transferring);
        let started = Instant::now();
        let mut sampled = 0_u64;
        let mut sample_at = Instant::now();
        let mut remaining = *size;
        let mut hasher = blake3::Hasher::new();
        let mut buffer = buffers
            .acquire(
                resources::adaptive_buffer_size(
                    *size,
                    resources::global_concurrency().current_target(),
                ),
                stop,
            )
            .ok_or(RequestError::Busy)?;
        while remaining > 0 {
            let requested = remaining.min(buffer.len() as u64) as usize;
            let read = reader
                .read(&mut buffer[..requested])
                .map_err(map_source_error)?;
            if read == 0 {
                return Err(RequestError::SourceChanged);
            }
            stream
                .write_all(&buffer[..read])
                .map_err(requests::client::io_error)?;
            hasher.update(&buffer[..read]);
            remaining -= read as u64;
            sampled = sampled.saturating_add(read as u64);
            if sample_at.elapsed() >= UI_INTERVAL {
                let elapsed = sample_at.elapsed().as_nanos().max(1);
                let speed = ((u128::from(sampled) * 1_000_000_000) / elapsed)
                    .min(u128::from(u64::MAX)) as u64;
                progress.file(*file_id, size - remaining, speed, Status::Transferring);
                sampled = 0;
                sample_at = Instant::now();
            }
        }
        let mut extra = [0_u8; 1];
        if reader.read(&mut extra).map_err(map_source_error)? != 0 {
            return Err(RequestError::SourceChanged);
        }
        stream
            .write_all(hasher.finalize().as_bytes())
            .map_err(requests::client::io_error)?;
        progress.file(*file_id, *size, 0, Status::Transferring);
        resources::observe_buffer_throughput(*size, started.elapsed());
    }
    stream.flush().map_err(requests::client::io_error)?;
    let response = http::read(stream, 32 * 1024)?;
    if !response.start.starts_with("HTTP/1.1 201 ") {
        return Err(serde_json::from_slice::<ErrorResponse>(&response.body)
            .map(|response| response.error)
            .unwrap_or(RequestError::InvalidResponse));
    }
    let ack: BatchUploadAck =
        serde_json::from_slice(&response.body).map_err(|_| RequestError::InvalidResponse)?;
    if ack.protocol_version != TRANSFER_VERSION
        || ack.request_id != request.request_id
        || ack.files.len() != entries.len()
        || ack
            .files
            .iter()
            .zip(&entries)
            .any(|(ack, (id, size))| !ack.valid_for(request.request_id, *id, *size))
    {
        return Err(RequestError::InvalidResponse);
    }
    for (id, size) in entries {
        progress.file(id, size, 0, Status::Completed);
    }
    if !response.keep_alive {
        connection.take();
    }
    Ok(())
}

// Keep source, progress, buffer and pooled-connection ownership explicit at the stream boundary.
#[allow(clippy::too_many_arguments)]
fn send_one(
    device: &Device,
    request: &TransferRequest,
    sources: &[SelectedItem],
    file_id: u64,
    progress: &ProgressWriter,
    buffers: &BufferPool,
    stop: &AtomicBool,
    connection: &mut Option<PooledConnection>,
) -> Result<(), RequestError> {
    let metadata = request
        .items
        .iter()
        .find(|item| item.id == file_id)
        .ok_or(RequestError::InvalidRequest)?;
    if metadata.kind == "directory" {
        return Err(RequestError::UnsupportedStorage);
    }
    let source = sources
        .iter()
        .find(|item| item.id.0 == file_id)
        .ok_or(RequestError::SourceChanged)?;
    let (mut reader, source_size) = storage::open_source(source).map_err(map_source_error)?;
    let size = metadata
        .size_bytes
        .or(source_size)
        .ok_or(RequestError::UnsupportedStorage)?;
    if size > MAX_FILE_BYTES || metadata.size_bytes.is_some_and(|expected| expected != size) {
        return Err(RequestError::SourceChanged);
    }
    ensure_connection(device, request, connection)?;
    let keep_alive = connection
        .as_ref()
        .is_some_and(|pooled| pooled.capabilities.supports("connection-reuse-v1"));
    let stream = &mut connection.as_mut().ok_or(RequestError::Unreachable)?.stream;
    let body_length = size
        .checked_add(HASH_BYTES)
        .ok_or(RequestError::InvalidRequest)?;
    let connection_header = if keep_alive { "keep-alive" } else { "close" };
    let header = format!(
        "PUT /v1/transfer/{}/files/{} HTTP/1.1\r\nHost: dosend.local\r\nContent-Type: application/octet-stream\r\nAuthorization: Bearer {}\r\nContent-Length: {body_length}\r\nX-Dosend-File-Length: {size}\r\nConnection: {connection_header}\r\n\r\n",
        request.request_id, file_id, request.response_token
    );
    stream
        .write_all(header.as_bytes())
        .map_err(requests::client::io_error)?;

    progress.file(file_id, 0, 0, Status::Transferring);
    let mut hasher = blake3::Hasher::new();
    let mut remaining = size;
    let preferred =
        resources::adaptive_buffer_size(size, resources::global_concurrency().current_target());
    let mut buffer = buffers.acquire(preferred, stop).ok_or(RequestError::Busy)?;
    let mut sample_bytes = 0_u64;
    let mut sample_at = Instant::now();
    while remaining > 0 {
        let requested = remaining.min(buffer.len() as u64) as usize;
        let read = reader
            .read(&mut buffer[..requested])
            .map_err(map_source_error)?;
        if read == 0 {
            return Err(RequestError::SourceChanged);
        }
        stream
            .write_all(&buffer[..read])
            .map_err(requests::client::io_error)?;
        hasher.update(&buffer[..read]);
        remaining -= read as u64;
        sample_bytes = sample_bytes.saturating_add(read as u64);
        if sample_at.elapsed() >= UI_INTERVAL {
            let elapsed = sample_at.elapsed().as_nanos().max(1);
            let speed = ((u128::from(sample_bytes) * 1_000_000_000) / elapsed)
                .min(u128::from(u64::MAX)) as u64;
            progress.file(file_id, size - remaining, speed, Status::Transferring);
            sample_bytes = 0;
            sample_at = Instant::now();
        }
    }
    let mut extra = [0_u8; 1];
    if reader.read(&mut extra).map_err(map_source_error)? != 0 {
        return Err(RequestError::SourceChanged);
    }
    let hash = hasher.finalize();
    stream
        .write_all(hash.as_bytes())
        .and_then(|_| stream.flush())
        .map_err(requests::client::io_error)?;
    let response = http::read(stream, 4096)?;
    if response.content_type.as_deref() != Some("application/json") {
        return Err(RequestError::InvalidResponse);
    }
    if !response.start.starts_with("HTTP/1.1 201 ") {
        return Err(serde_json::from_slice::<ErrorResponse>(&response.body)
            .map(|response| response.error)
            .unwrap_or(RequestError::InvalidResponse));
    }
    let ack: UploadAck =
        serde_json::from_slice(&response.body).map_err(|_| RequestError::InvalidResponse)?;
    if !ack.valid_for(request.request_id, file_id, size) || ack.protocol_version != TRANSFER_VERSION
    {
        return Err(RequestError::InvalidResponse);
    }
    if !response.keep_alive {
        connection.take();
    }
    progress.file(file_id, size, 0, Status::Completed);
    Ok(())
}

pub(super) fn map_source_error(error: io::Error) -> RequestError {
    match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied => {
            RequestError::StorageUnavailable
        }
        io::ErrorKind::InvalidInput | io::ErrorKind::Unsupported => {
            RequestError::UnsupportedStorage
        }
        _ => RequestError::SourceChanged,
    }
}
