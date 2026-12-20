//! Parallel sender for large, seekable local files.
use std::{
    collections::HashSet,
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::Instant,
};

use crate::{
    domain::{
        Device,
        request::{ErrorResponse, RequestError, TransferRequest},
        send::SelectedItem,
        transfer::Status,
    },
    services::{
        discovery::quic::TransportStream,
        requests::{self, http},
        transfer::{
            protocol::{HASH_BYTES, SegmentFileStatus, SegmentUploadAck, TRANSFER_VERSION},
            resources::{self, AdaptiveConcurrency, BufferPool},
        },
    },
};

const HASH_BUFFER_BYTES: usize = 256 * 1024;

// Explicit collaborators make buffer, cancellation and adaptive-worker ownership clear.
#[allow(clippy::too_many_arguments)]
pub(super) fn send_file(
    device: &Device,
    request: &TransferRequest,
    source: &SelectedItem,
    file_id: u64,
    file_size: u64,
    remote: Option<&SegmentFileStatus>,
    preference: crate::services::transport::TransportPreference,
    transport: crate::services::transport::TransportKind,
    quic_port: Option<u16>,
    network_generation: u64,
    progress: &super::progress::ProgressWriter,
    buffers: &BufferPool,
    stop: &AtomicBool,
    controller: &'static AdaptiveConcurrency,
) -> Result<(), RequestError> {
    let path = source
        .source
        .path()
        .ok_or(RequestError::UnsupportedStorage)?;
    if std::fs::metadata(path)
        .map_err(super::sender::map_source_error)?
        .len()
        != file_size
    {
        return Err(RequestError::SourceChanged);
    }
    let file_hash = hash_file(path, file_size, buffers, stop)?;
    let segment_size = super::segments::DEFAULT_SEGMENT_BYTES;
    let count = file_size
        .checked_add(segment_size - 1)
        .ok_or(RequestError::InvalidRequest)?
        / segment_size;
    let count = u32::try_from(count).map_err(|_| RequestError::InvalidRequest)?;
    let completed = validate_remote(remote, file_id, file_size, segment_size, file_hash, count)?;
    let completed_bytes = completed.iter().fold(0_u64, |total, index| {
        total.saturating_add(segment_length(file_size, segment_size, *index))
    });
    let transferred = Arc::new(AtomicU64::new(completed_bytes));
    progress.file(file_id, completed_bytes, 0, Status::Transferring);

    let next = Arc::new(AtomicUsize::new(0));
    let completed = Arc::new(completed);
    let first_error = Arc::new(Mutex::new(None));
    let worker_count = usize::try_from(count)
        .unwrap_or(usize::MAX)
        .min(resources::max_workers())
        .min(controller.current_target().max(1));
    std::thread::scope(|scope| {
        let mut workers = Vec::with_capacity(worker_count);
        for worker_id in 0..worker_count {
            let worker_next = next.clone();
            let worker_completed = completed.clone();
            let worker_transferred = transferred.clone();
            let worker_error = first_error.clone();
            let worker = std::thread::Builder::new()
                .name(format!("dosend-segment-{worker_id}"))
                .spawn_scoped(scope, move || {
                    let mut connection = None;
                    let mut input = match File::open(path) {
                        Ok(file) => file,
                        Err(error) => {
                            set_first_error(&worker_error, super::sender::map_source_error(error));
                            return;
                        }
                    };
                    loop {
                        if stop.load(Ordering::Acquire) || has_error(&worker_error) {
                            break;
                        }
                        let index = worker_next.fetch_add(1, Ordering::AcqRel);
                        if index >= count as usize {
                            break;
                        }
                        let index = index as u32;
                        if worker_completed.contains(&index) {
                            continue;
                        }
                        let Some(_permit) = controller.acquire(stop) else {
                            break;
                        };
                        let length = segment_length(file_size, segment_size, index);
                        let started = Instant::now();
                        let result = send_segment(
                            device,
                            request,
                            file_id,
                            file_size,
                            segment_size,
                            index,
                            length,
                            file_hash,
                            &mut input,
                            &mut connection,
                            preference,
                            transport,
                            quic_port,
                            network_generation,
                            buffers,
                            stop,
                        );
                        let elapsed = started.elapsed();
                        controller.observe(length, elapsed, result.is_ok());
                        match result {
                            Ok(()) => {
                                let total = worker_transferred
                                    .fetch_add(length, Ordering::AcqRel)
                                    .saturating_add(length);
                                let speed = ((u128::from(length) * 1_000_000_000)
                                    / elapsed.as_nanos().max(1))
                                .min(u128::from(u64::MAX))
                                    as u64;
                                progress.file(
                                    file_id,
                                    total.min(file_size),
                                    speed,
                                    Status::Transferring,
                                );
                            }
                            Err(error) => {
                                connection.take();
                                set_first_error(&worker_error, error);
                                break;
                            }
                        }
                    }
                });
            match worker {
                Ok(worker) => workers.push(worker),
                Err(_) => {
                    set_first_error(&first_error, RequestError::Busy);
                    break;
                }
            }
        }
        for worker in workers {
            if worker.join().is_err() {
                set_first_error(&first_error, RequestError::Busy);
            }
        }
    });
    if let Some(error) = first_error.lock().ok().and_then(|mut error| error.take()) {
        return Err(error);
    }
    if stop.load(Ordering::Acquire) {
        return Err(RequestError::Cancelled);
    }
    if transferred.load(Ordering::Acquire) != file_size {
        return Err(RequestError::InvalidResponse);
    }
    progress.file(file_id, file_size, 0, Status::Completed);
    Ok(())
}

fn hash_file(
    path: &std::path::Path,
    expected_size: u64,
    buffers: &BufferPool,
    stop: &AtomicBool,
) -> Result<[u8; 32], RequestError> {
    let mut file = File::open(path).map_err(super::sender::map_source_error)?;
    let mut buffer = buffers
        .acquire(HASH_BUFFER_BYTES, stop)
        .ok_or(RequestError::Busy)?;
    let mut hasher = blake3::Hasher::new();
    let mut total = 0_u64;
    loop {
        if stop.load(Ordering::Acquire) {
            return Err(RequestError::Cancelled);
        }
        let read = file
            .read(&mut buffer)
            .map_err(super::sender::map_source_error)?;
        if read == 0 {
            break;
        }
        total = total
            .checked_add(read as u64)
            .ok_or(RequestError::SourceChanged)?;
        hasher.update(&buffer[..read]);
    }
    if total != expected_size {
        return Err(RequestError::SourceChanged);
    }
    Ok(*hasher.finalize().as_bytes())
}

fn validate_remote(
    remote: Option<&SegmentFileStatus>,
    file_id: u64,
    file_size: u64,
    segment_size: u64,
    file_hash: [u8; 32],
    count: u32,
) -> Result<HashSet<u32>, RequestError> {
    let Some(remote) = remote.filter(|remote| remote.file_id == file_id) else {
        return Ok(HashSet::new());
    };
    if remote.file_size != file_size
        || remote.segment_size != segment_size
        || remote.file_hash != file_hash
    {
        return Err(RequestError::SourceChanged);
    }
    let mut completed = HashSet::new();
    for index in &remote.completed_segments {
        if *index >= count || !completed.insert(*index) {
            return Err(RequestError::InvalidResponse);
        }
    }
    Ok(completed)
}

fn segment_length(file_size: u64, segment_size: u64, index: u32) -> u64 {
    file_size
        .saturating_sub(u64::from(index).saturating_mul(segment_size))
        .min(segment_size)
}

#[allow(clippy::too_many_arguments)]
fn send_segment(
    device: &Device,
    request: &TransferRequest,
    file_id: u64,
    file_size: u64,
    segment_size: u64,
    index: u32,
    length: u64,
    file_hash: [u8; 32],
    input: &mut File,
    connection: &mut Option<TransportStream>,
    preference: crate::services::transport::TransportPreference,
    transport: crate::services::transport::TransportKind,
    quic_port: Option<u16>,
    network_generation: u64,
    buffers: &BufferPool,
    stop: &AtomicBool,
) -> Result<(), RequestError> {
    if connection.is_none() {
        *connection = Some(super::sender::open_parallel_stream(
            device,
            request.request_id,
            request.sender_id,
            transport,
            preference,
            quic_port,
            network_generation,
        )?);
    }
    let offset = u64::from(index)
        .checked_mul(segment_size)
        .ok_or(RequestError::InvalidRequest)?;
    let body_length = length
        .checked_add(HASH_BYTES)
        .ok_or(RequestError::InvalidRequest)?;
    let hash_hex = file_hash
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let header = format!(
        "PUT /v1/transfer/{}/files/{file_id}/segments/{index} HTTP/1.1\r\nHost: dosend.local\r\nContent-Type: application/octet-stream\r\nAuthorization: Bearer {}\r\nContent-Length: {body_length}\r\nX-Dosend-File-Length: {file_size}\r\nX-Dosend-Segment-Size: {segment_size}\r\nX-Dosend-Segment-Index: {index}\r\nX-Dosend-Segment-Offset: {offset}\r\nX-Dosend-Segment-Length: {length}\r\nX-Dosend-File-Hash: {hash_hex}\r\nConnection: keep-alive\r\n\r\n",
        request.request_id, request.response_token
    );
    let stream = connection.as_mut().ok_or(RequestError::Unreachable)?;
    stream
        .write_all(header.as_bytes())
        .map_err(requests::client::io_error)?;
    input
        .seek(SeekFrom::Start(offset))
        .map_err(super::sender::map_source_error)?;
    let mut buffer = buffers
        .acquire(resources::adaptive_buffer_size(length, 1), stop)
        .ok_or(RequestError::Busy)?;
    let mut hasher = blake3::Hasher::new();
    let mut remaining = length;
    while remaining > 0 {
        if stop.load(Ordering::Acquire) {
            return Err(RequestError::Cancelled);
        }
        let requested = remaining.min(buffer.len() as u64) as usize;
        let read = input
            .read(&mut buffer[..requested])
            .map_err(requests::client::io_error)?;
        if read == 0 {
            return Err(RequestError::SourceChanged);
        }
        stream
            .write_all(&buffer[..read])
            .map_err(requests::client::io_error)?;
        hasher.update(&buffer[..read]);
        remaining -= read as u64;
    }
    stream
        .write_all(hasher.finalize().as_bytes())
        .and_then(|_| stream.flush())
        .map_err(requests::client::io_error)?;
    let response = http::read(stream, 4096)?;
    if !response.start.starts_with("HTTP/1.1 201 ") {
        connection.take();
        return Err(serde_json::from_slice::<ErrorResponse>(&response.body)
            .map(|error| error.error)
            .unwrap_or(RequestError::InvalidResponse));
    }
    let ack: SegmentUploadAck =
        serde_json::from_slice(&response.body).map_err(|_| RequestError::InvalidResponse)?;
    if ack.protocol_version != TRANSFER_VERSION
        || ack.request_id != request.request_id
        || ack.file_id != file_id
        || ack.segment_index != index
        || ack.received_bytes != length
    {
        connection.take();
        return Err(RequestError::InvalidResponse);
    }
    if !response.keep_alive {
        connection.take();
    }
    Ok(())
}

fn has_error(error: &Mutex<Option<RequestError>>) -> bool {
    error.lock().map(|error| error.is_some()).unwrap_or(true)
}

fn set_first_error(error: &Mutex<Option<RequestError>>, value: RequestError) {
    if let Ok(mut error) = error.lock() {
        error.get_or_insert(value);
    }
}
