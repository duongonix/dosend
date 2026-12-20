use std::{
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
    time::{Duration, Instant},
};

use uuid::Uuid;

use crate::{
    domain::request::RequestError,
    services::{
        requests::{Inbox, http},
        transfer::{
            protocol::{HASH_BYTES, MAX_FILE_BYTES, SegmentUploadAck, TRANSFER_VERSION},
            segments::{self, SegmentRegistry, SharedSegmentFile},
            storage,
        },
    },
};

const BUFFER_BYTES: usize = 256 * 1024;
const UI_INTERVAL: Duration = Duration::from_millis(200);

pub(crate) fn receive(
    stream: &mut (impl Read + Write),
    head: http::Head,
    inbox: &Inbox,
    registry: &SegmentRegistry,
    recipient: Uuid,
    sender_fingerprint: [u8; 32],
    receive_root: Option<&Path>,
) -> Result<SegmentUploadAck, RequestError> {
    let (session, file_id, route_index) = parse_route(&head.start)?;
    let token = super::receiver::parse_token(head.authorization.as_deref())?;
    if head.content_type.as_deref() != Some("application/octet-stream") {
        return Err(RequestError::InvalidRequest);
    }
    let file_size = head.file_length.ok_or(RequestError::InvalidRequest)?;
    let segment_size = head.segment_size.ok_or(RequestError::InvalidRequest)?;
    let index = head.segment_index.ok_or(RequestError::InvalidRequest)?;
    if route_index != index {
        return Err(RequestError::InvalidRequest);
    }
    let file_hash = decode_hash(
        head.file_hash
            .as_deref()
            .ok_or(RequestError::InvalidRequest)?,
    )?;
    let request =
        inbox.session_request_authenticated(session, token, recipient, sender_fingerprint)?;
    let item = request
        .items
        .iter()
        .find(|item| item.id == file_id)
        .filter(|item| item.kind != "directory" && item.size_bytes == Some(file_size))
        .cloned()
        .ok_or(RequestError::InvalidRequest)?;
    let destination = inbox.session_receive_destination(session, token, recipient)?;
    let root =
        storage::receive_root_for_destination(&destination, receive_root).map_err(|error| {
            match error.kind() {
                std::io::ErrorKind::Unsupported => RequestError::UnsupportedStorage,
                _ => RequestError::StorageUnavailable,
            }
        })?;
    let count = file_size
        .checked_add(segment_size.saturating_sub(1))
        .ok_or(RequestError::InvalidRequest)?
        / segment_size.max(1);
    if !segments::validate_manifest(file_size, segment_size, count as usize)
        || u64::from(index) >= count
    {
        return Err(RequestError::InvalidRequest);
    }
    let offset = u64::from(index)
        .checked_mul(segment_size)
        .ok_or(RequestError::InvalidRequest)?;
    let length = (file_size - offset).min(segment_size);
    if head.segment_offset != Some(offset) || head.segment_length != Some(length) {
        return Err(RequestError::InvalidRequest);
    }
    let body_length = head.content_length.ok_or(RequestError::InvalidRequest)?;
    if body_length
        != length
            .checked_add(HASH_BYTES)
            .ok_or(RequestError::InvalidRequest)?
        || body_length > MAX_FILE_BYTES + HASH_BYTES
    {
        return Err(RequestError::InvalidRequest);
    }

    let file = registry.get_or_create(session, file_id, || {
        segments::create_file_state(
            session,
            file_id,
            file_size,
            segment_size,
            file_hash,
            item.clone(),
            destination.clone(),
            root.clone(),
        )
    })?;
    validate_manifest(&file, file_size, segment_size, file_hash)?;
    let result = receive_segment(
        stream,
        head,
        inbox,
        registry,
        &file,
        session,
        token,
        recipient,
        sender_fingerprint,
        file_id,
        index,
        offset,
        length,
    );
    // Non-retryable segment failures must leave the accepted request in a terminal state.
    // Transient route errors are retried by the sender; Busy can mean a parallel segment is
    // already finalizing the same file.
    if result.as_ref().is_err_and(|error| {
        !matches!(
            *error,
            RequestError::Busy
                | RequestError::Timeout
                | RequestError::Unreachable
                | RequestError::Expired
                | RequestError::PolicyRejected
        )
    }) {
        inbox.fail_segmented_upload_authenticated(
            session,
            token,
            recipient,
            sender_fingerprint,
            file_id,
        );
    }
    result
}

// Keep the authenticated session and validated segment metadata explicit at the write boundary.
#[allow(clippy::too_many_arguments)]
fn receive_segment(
    stream: &mut (impl Read + Write),
    head: http::Head,
    inbox: &Inbox,
    registry: &SegmentRegistry,
    file: &SharedSegmentFile,
    session: Uuid,
    token: Uuid,
    recipient: Uuid,
    sender_fingerprint: [u8; 32],
    file_id: u64,
    index: u32,
    offset: u64,
    length: u64,
) -> Result<SegmentUploadAck, RequestError> {
    let (segment_lock, writer, checkpoint, completed) = {
        let state = file.lock().map_err(|_| RequestError::Busy)?;
        if state.finalizing {
            return Err(RequestError::Busy);
        }
        let lock = state
            .segment_locks
            .get(index as usize)
            .cloned()
            .ok_or(RequestError::InvalidRequest)?;
        (
            lock,
            state.writer.clone(),
            state.checkpoint.clone(),
            state.completed[index as usize],
        )
    };
    let _segment_guard = segment_lock.lock().map_err(|_| RequestError::Busy)?;
    let mut body = http::BodyReader::new(&head.prefix, stream);
    let mut hasher = blake3::Hasher::new();
    let mut remaining = length;
    let mut written = 0_u64;
    let mut sampled = 0_u64;
    let mut sample_at = Instant::now();
    let mut buffer = [0_u8; BUFFER_BYTES];
    while remaining > 0 {
        let requested = remaining.min(buffer.len() as u64) as usize;
        let read = body
            .read(&mut buffer[..requested])
            .map_err(crate::services::requests::client::io_error)?;
        if read == 0 {
            return Err(RequestError::InvalidRequest);
        }
        hasher.update(&buffer[..read]);
        if !completed {
            let mut output = writer.lock().map_err(|_| RequestError::Busy)?;
            let output = output.as_mut().ok_or(RequestError::Busy)?;
            output
                .seek(SeekFrom::Start(offset + written))
                .and_then(|_| output.write_all(&buffer[..read]))
                .map_err(|_| RequestError::StorageUnavailable)?;
        }
        written = written.saturating_add(read as u64);
        remaining -= read as u64;
        sampled = sampled.saturating_add(read as u64);
        if sample_at.elapsed() >= UI_INTERVAL {
            publish_segment_progress(
                inbox,
                file,
                session,
                token,
                recipient,
                sender_fingerprint,
                file_id,
                index,
                written,
                completed,
                sampled,
                sample_at.elapsed(),
            )?;
            sampled = 0;
            sample_at = Instant::now();
        }
    }
    let mut expected_segment_hash = [0_u8; HASH_BYTES as usize];
    body.read_exact(&mut expected_segment_hash)
        .map_err(crate::services::requests::client::io_error)?;
    let segment_hash = *hasher.finalize().as_bytes();
    if segment_hash != expected_segment_hash {
        return Err(RequestError::IntegrityMismatch);
    }

    let all_complete = {
        let mut state = file.lock().map_err(|_| RequestError::Busy)?;
        if !state.completed[index as usize] {
            writer
                .lock()
                .map_err(|_| RequestError::Busy)?
                .as_mut()
                .ok_or(RequestError::Busy)?
                .sync_data()
                .map_err(|_| RequestError::StorageUnavailable)?;
            let count = state.completed.len() as u32;
            crate::services::transfer::storage::checkpoint_segment(
                checkpoint
                    .lock()
                    .map_err(|_| RequestError::Busy)?
                    .as_mut()
                    .ok_or(RequestError::Busy)?,
                index,
                count,
                segment_hash,
            )
            .map_err(|_| RequestError::StorageUnavailable)?;
            state.completed[index as usize] = true;
            state.in_flight[index as usize] = length;
        }
        state.reported_bytes = state.reported_bytes.max(state.in_flight.iter().sum());
        let reported = state.reported_bytes;
        drop(state);
        inbox.segment_upload_progress_authenticated(
            session,
            token,
            recipient,
            sender_fingerprint,
            file_id,
            reported,
            0,
        )?;
        let mut state = file.lock().map_err(|_| RequestError::Busy)?;
        let all_complete = state.completed.iter().all(|complete| *complete);
        if all_complete && !state.finalizing {
            state.finalizing = true;
            true
        } else {
            false
        }
    };

    let file_completed = if all_complete {
        finalize_file(
            inbox,
            registry,
            file,
            session,
            token,
            recipient,
            sender_fingerprint,
            file_id,
        )?
    } else {
        false
    };
    let received_bytes = length;
    Ok(SegmentUploadAck {
        protocol_version: TRANSFER_VERSION,
        request_id: session,
        file_id,
        segment_index: index,
        received_bytes,
        file_completed,
    })
}

#[allow(clippy::too_many_arguments)]
fn publish_segment_progress(
    inbox: &Inbox,
    file: &SharedSegmentFile,
    session: Uuid,
    token: Uuid,
    recipient: Uuid,
    sender_fingerprint: [u8; 32],
    file_id: u64,
    index: u32,
    written: u64,
    completed: bool,
    sampled: u64,
    elapsed: Duration,
) -> Result<(), RequestError> {
    if completed {
        return Ok(());
    }
    let reported = {
        let mut state = file.lock().map_err(|_| RequestError::Busy)?;
        let at = index as usize;
        state.in_flight[at] = state.in_flight[at].max(written);
        let total = state.in_flight.iter().sum::<u64>();
        state.reported_bytes = state.reported_bytes.max(total);
        state.reported_bytes
    };
    let speed = ((u128::from(sampled) * 1_000_000_000) / elapsed.as_nanos().max(1))
        .min(u128::from(u64::MAX)) as u64;
    inbox.segment_upload_progress_authenticated(
        session,
        token,
        recipient,
        sender_fingerprint,
        file_id,
        reported,
        speed,
    )
}

#[allow(clippy::too_many_arguments)]
fn finalize_file(
    inbox: &Inbox,
    registry: &SegmentRegistry,
    file: &SharedSegmentFile,
    session: Uuid,
    token: Uuid,
    recipient: Uuid,
    sender_fingerprint: [u8; 32],
    file_id: u64,
) -> Result<bool, RequestError> {
    let (path, file_size, expected_hash, destination, root, item, writer, checkpoint) = {
        let state = file.lock().map_err(|_| RequestError::Busy)?;
        (
            state.partial_path.clone(),
            state.file_size,
            state.file_hash,
            state.destination.clone(),
            state.root.clone(),
            state.item.clone(),
            state.writer.clone(),
            state.checkpoint.clone(),
        )
    };
    let result = (|| {
        let writer = writer
            .lock()
            .map_err(|_| RequestError::Busy)?
            .take()
            .ok_or(RequestError::Busy)?;
        writer
            .sync_all()
            .map_err(|_| RequestError::StorageUnavailable)?;
        drop(writer);
        checkpoint.lock().map_err(|_| RequestError::Busy)?.take();
        inbox.begin_upload_authenticated(
            session,
            token,
            recipient,
            file_id,
            file_size,
            sender_fingerprint,
        )?;
        verify_file_hash(&path, expected_hash)?;
        let published = storage::publish_received_file(
            &destination,
            &path,
            &root,
            &storage::final_name(&item),
            item.mime_type.as_deref(),
        )
        .map_err(|_| RequestError::StorageUnavailable)?;
        if let Err(error) = inbox.complete_upload(session, token, recipient, file_id, file_size) {
            storage::remove_published_file(&published);
            return Err(error);
        }
        Ok(())
    })();
    if let Err(error) = result {
        storage::remove_partial(&path);
        registry.remove(session, file_id);
        inbox.fail_upload(session, token, recipient, file_id);
        inbox.fail_segmented_upload_authenticated(
            session,
            token,
            recipient,
            sender_fingerprint,
            file_id,
        );
        return Err(error);
    }
    registry.remove(session, file_id);
    Ok(true)
}

fn verify_file_hash(path: &Path, expected: [u8; 32]) -> Result<(), RequestError> {
    let mut input = std::fs::File::open(path).map_err(|_| RequestError::StorageUnavailable)?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = [0_u8; BUFFER_BYTES];
    loop {
        let read = input
            .read(&mut buffer)
            .map_err(|_| RequestError::StorageUnavailable)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    if hasher.finalize().as_bytes() == &expected {
        Ok(())
    } else {
        Err(RequestError::IntegrityMismatch)
    }
}

fn validate_manifest(
    file: &SharedSegmentFile,
    file_size: u64,
    segment_size: u64,
    file_hash: [u8; 32],
) -> Result<(), RequestError> {
    let state = file.lock().map_err(|_| RequestError::Busy)?;
    if state.finalizing {
        return Err(RequestError::Busy);
    }
    if state.file_size != file_size
        || state.segment_size != segment_size
        || state.file_hash != file_hash
    {
        return Err(RequestError::SourceChanged);
    }
    Ok(())
}

fn parse_route(start: &str) -> Result<(Uuid, u64, u32), RequestError> {
    let mut parts = start.split_ascii_whitespace();
    if parts.next() != Some("PUT") || parts.next().is_none() || parts.next() != Some("HTTP/1.1") {
        return Err(RequestError::InvalidRequest);
    }
    let mut route = start
        .split_ascii_whitespace()
        .nth(1)
        .ok_or(RequestError::InvalidRequest)?
        .split('/');
    if route.next() != Some("") || route.next() != Some("v1") || route.next() != Some("transfer") {
        return Err(RequestError::InvalidRequest);
    }
    let session = route
        .next()
        .and_then(|value| Uuid::parse_str(value).ok())
        .filter(|value| !value.is_nil())
        .ok_or(RequestError::InvalidRequest)?;
    if route.next() != Some("files") {
        return Err(RequestError::InvalidRequest);
    }
    let file_id = route
        .next()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| *value != 0)
        .ok_or(RequestError::InvalidRequest)?;
    if route.next() != Some("segments") {
        return Err(RequestError::InvalidRequest);
    }
    let index = route
        .next()
        .and_then(|value| value.parse::<u32>().ok())
        .ok_or(RequestError::InvalidRequest)?;
    if route.next().is_some() {
        return Err(RequestError::InvalidRequest);
    }
    Ok((session, file_id, index))
}

fn decode_hash(value: &str) -> Result<[u8; 32], RequestError> {
    if value.len() != 64 {
        return Err(RequestError::InvalidRequest);
    }
    let mut hash = [0_u8; 32];
    for (index, byte) in hash.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&value[index * 2..index * 2 + 2], 16)
            .map_err(|_| RequestError::InvalidRequest)?;
    }
    Ok(hash)
}
