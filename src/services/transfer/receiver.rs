use std::{
    io::{Read, Write},
    path::Path,
    time::{Duration, Instant},
};

use uuid::Uuid;

use crate::{
    domain::request::RequestError,
    services::{
        requests::{Inbox, http},
        settings::ReceiveDestination,
        transfer::storage,
    },
};

use super::protocol::{HASH_BYTES, MAX_FILE_BYTES, TRANSFER_VERSION, UploadAck};

const BUFFER_BYTES: usize = 256 * 1024;
const UI_INTERVAL: Duration = Duration::from_millis(200);

pub fn is_upload(start: &str) -> bool {
    start.starts_with("PUT /v1/transfer/")
}

pub struct AuthorizedUpload {
    head: http::Head,
    session: Uuid,
    token: Uuid,
    file: u64,
    file_length: u64,
    item: crate::domain::request::RequestItem,
    receive_destination: ReceiveDestination,
}

pub fn authorize_upload(
    head: http::Head,
    inbox: &Inbox,
    recipient: Uuid,
    sender_fingerprint: [u8; 32],
) -> Result<AuthorizedUpload, RequestError> {
    let (session, file) = parse_route(&head.start)?;
    let token = parse_token(head.authorization.as_deref())?;
    if head.content_type.as_deref() != Some("application/octet-stream") {
        return Err(RequestError::InvalidRequest);
    }
    let body_length = head.content_length.ok_or(RequestError::InvalidRequest)?;
    let file_length = head.file_length.ok_or(RequestError::InvalidRequest)?;
    if file_length > MAX_FILE_BYTES || file_length.checked_add(HASH_BYTES) != Some(body_length) {
        return Err(RequestError::InvalidRequest);
    }
    let request = inbox.begin_upload_authenticated(
        session,
        token,
        recipient,
        file,
        file_length,
        sender_fingerprint,
    )?;
    let receive_destination = inbox.session_receive_destination(session, token, recipient)?;
    let item = request
        .items
        .iter()
        .find(|item| item.id == file)
        .cloned()
        .ok_or(RequestError::InvalidRequest)?;
    Ok(AuthorizedUpload {
        head,
        session,
        token,
        file,
        file_length,
        item,
        receive_destination,
    })
}

pub fn receive_authorized(
    stream: &mut (impl Read + Write),
    upload: AuthorizedUpload,
    inbox: &Inbox,
    recipient: Uuid,
    receive_root: Option<&Path>,
) -> Result<UploadAck, RequestError> {
    let session = upload.session;
    let token = upload.token;
    let file = upload.file;
    let result = receive_body_and_finalize(stream, upload, inbox, recipient, receive_root);
    if result.is_err() {
        inbox.fail_upload(session, token, recipient, file);
    }
    result
}

fn receive_body_and_finalize(
    stream: &mut (impl Read + Write),
    upload: AuthorizedUpload,
    inbox: &Inbox,
    recipient: Uuid,
    receive_root: Option<&Path>,
) -> Result<UploadAck, RequestError> {
    let AuthorizedUpload {
        head,
        session,
        token,
        file,
        file_length,
        item,
        receive_destination,
    } = upload;
    let root = storage::receive_root_for_destination(&receive_destination, receive_root).map_err(
        |error| match error.kind() {
            std::io::ErrorKind::Unsupported => RequestError::UnsupportedStorage,
            _ => RequestError::StorageUnavailable,
        },
    )?;
    let (partial, mut destination) =
        storage::create_temp(&root, session, file).map_err(|_| RequestError::StorageUnavailable)?;
    let progress = UploadProgress {
        inbox,
        session,
        token,
        recipient,
        file,
    };
    let received = receive_body(
        stream,
        &head.prefix,
        file_length,
        &mut destination,
        &progress,
    );
    let actual_bytes = match received {
        Ok((bytes, _hash)) => bytes,
        Err(error) => {
            drop(destination);
            storage::remove_partial(&partial);
            return Err(error);
        }
    };
    if destination.sync_all().is_err() {
        drop(destination);
        storage::remove_partial(&partial);
        return Err(RequestError::StorageUnavailable);
    }
    drop(destination);
    let published = match storage::publish_received_file(
        &receive_destination,
        &partial,
        &root,
        &storage::final_name(&item),
        item.mime_type.as_deref(),
    ) {
        Ok(file) => file,
        Err(_) => {
            storage::remove_partial(&partial);
            return Err(RequestError::StorageUnavailable);
        }
    };
    storage::remove_partial(&partial);
    if let Err(error) = inbox.complete_upload(session, token, recipient, file, actual_bytes) {
        storage::remove_published_file(&published);
        return Err(error);
    }
    Ok(UploadAck {
        protocol_version: TRANSFER_VERSION,
        request_id: session,
        file_id: file,
        received_bytes: actual_bytes,
    })
}

fn receive_body(
    stream: &mut (impl Read + Write),
    prefix: &[u8],
    length: u64,
    destination: &mut std::fs::File,
    progress: &UploadProgress<'_>,
) -> Result<(u64, [u8; 32]), RequestError> {
    let mut body = http::BodyReader::new(prefix, stream);
    receive_data(&mut body, length, destination, progress)
}

fn receive_data(
    body: &mut impl Read,
    length: u64,
    destination: &mut std::fs::File,
    progress: &UploadProgress<'_>,
) -> Result<(u64, [u8; 32]), RequestError> {
    let mut remaining = length;
    let mut buffer = [0_u8; BUFFER_BYTES];
    let mut hasher = blake3::Hasher::new();
    let mut transferred = 0_u64;
    let mut sampled = 0_u64;
    let mut last_sample = Instant::now();
    while remaining > 0 {
        let requested = remaining.min(buffer.len() as u64) as usize;
        let read = body
            .read(&mut buffer[..requested])
            .map_err(|_| RequestError::InvalidRequest)?;
        if read == 0 {
            return Err(RequestError::InvalidRequest);
        }
        destination
            .write_all(&buffer[..read])
            .map_err(|_| RequestError::StorageUnavailable)?;
        hasher.update(&buffer[..read]);
        remaining -= read as u64;
        transferred = transferred.saturating_add(read as u64);
        sampled = sampled.saturating_add(read as u64);
        if last_sample.elapsed() >= UI_INTERVAL {
            let elapsed = last_sample.elapsed().as_nanos().max(1);
            let speed =
                ((u128::from(sampled) * 1_000_000_000) / elapsed).min(u128::from(u64::MAX)) as u64;
            progress.update(transferred, speed)?;
            sampled = 0;
            last_sample = Instant::now();
        }
    }
    let mut expected_hash = [0_u8; 32];
    body.read_exact(&mut expected_hash)
        .map_err(|_| RequestError::InvalidRequest)?;
    let actual_hash = *hasher.finalize().as_bytes();
    if expected_hash != actual_hash {
        return Err(RequestError::IntegrityMismatch);
    }
    progress.update(transferred, 0)?;
    Ok((transferred, actual_hash))
}

struct UploadProgress<'a> {
    inbox: &'a Inbox,
    session: Uuid,
    token: Uuid,
    recipient: Uuid,
    file: u64,
}

impl UploadProgress<'_> {
    fn update(&self, bytes: u64, speed: u64) -> Result<(), RequestError> {
        self.inbox.upload_progress(
            self.session,
            self.token,
            self.recipient,
            self.file,
            bytes,
            speed,
        )
    }
}

pub fn is_segment_upload(start: &str) -> bool {
    start.starts_with("PUT /v1/transfer/")
        && start.contains("/files/")
        && start.contains("/segments/")
}

pub fn is_batch_upload(start: &str) -> bool {
    start.starts_with("PUT /v1/transfer/") && start.contains("/batch HTTP/1.1")
}

pub fn receive_batch_authorized(
    stream: &mut (impl Read + Write),
    head: http::Head,
    inbox: &Inbox,
    recipient: Uuid,
    sender_fingerprint: [u8; 32],
    receive_root: Option<&Path>,
) -> Result<super::protocol::BatchUploadAck, RequestError> {
    use std::collections::HashSet;

    use super::protocol::{
        BatchUploadAck, MAX_BATCH_BYTES, MAX_BATCH_FILES, TRANSFER_VERSION, UploadAck,
    };

    let session = parse_batch_route(&head.start)?;
    let token = parse_token(head.authorization.as_deref())?;
    if head.content_type.as_deref() != Some("application/octet-stream") {
        return Err(RequestError::InvalidRequest);
    }
    let body_length = head.content_length.ok_or(RequestError::InvalidRequest)?;
    let max_overhead = 6_u64 + (MAX_BATCH_FILES as u64 * 48);
    if body_length < 6 || body_length > MAX_BATCH_BYTES + max_overhead {
        return Err(RequestError::InvalidRequest);
    }

    let mut body = http::BodyReader::new(&head.prefix, stream);
    let mut prefix = [0_u8; 6];
    body.read_exact(&mut prefix)
        .map_err(|_| RequestError::InvalidRequest)?;
    if &prefix[..4] != b"DSB1" {
        return Err(RequestError::InvalidRequest);
    }
    let count = usize::from(u16::from_be_bytes([prefix[4], prefix[5]]));
    if !(2..=MAX_BATCH_FILES).contains(&count) {
        return Err(RequestError::InvalidRequest);
    }

    let mut consumed = 6_u64;
    let mut total_payload = 0_u64;
    let mut seen = HashSet::with_capacity(count);
    let mut acknowledgements = Vec::with_capacity(count);
    for _ in 0..count {
        let mut entry = [0_u8; 16];
        body.read_exact(&mut entry)
            .map_err(|_| RequestError::InvalidRequest)?;
        consumed = consumed
            .checked_add(entry.len() as u64)
            .ok_or(RequestError::InvalidRequest)?;
        let file = u64::from_be_bytes(
            entry[..8]
                .try_into()
                .map_err(|_| RequestError::InvalidRequest)?,
        );
        let size = u64::from_be_bytes(
            entry[8..]
                .try_into()
                .map_err(|_| RequestError::InvalidRequest)?,
        );
        if file == 0 || size > MAX_BATCH_BYTES || !seen.insert(file) {
            return Err(RequestError::InvalidRequest);
        }
        total_payload = total_payload
            .checked_add(size)
            .ok_or(RequestError::InvalidRequest)?;
        consumed = consumed
            .checked_add(size)
            .and_then(|value| value.checked_add(HASH_BYTES))
            .ok_or(RequestError::InvalidRequest)?;
        if total_payload > MAX_BATCH_BYTES || consumed > body_length {
            return Err(RequestError::InvalidRequest);
        }

        let manifest = inbox.begin_upload_authenticated(
            session,
            token,
            recipient,
            file,
            size,
            sender_fingerprint,
        )?;
        let mut upload_guard = UploadGuard::new(inbox, session, token, recipient, file);
        let item = manifest
            .items
            .iter()
            .find(|item| item.id == file)
            .filter(|item| {
                item.kind != "directory"
                    && item
                        .size_bytes
                        .is_none_or(|expected_size| expected_size == size)
            })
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
        let (partial, mut output) = storage::create_temp(&root, session, file)
            .map_err(|_| RequestError::StorageUnavailable)?;
        let progress = UploadProgress {
            inbox,
            session,
            token,
            recipient,
            file,
        };
        let received = receive_data(&mut body, size, &mut output, &progress);
        let received_bytes = match received {
            Ok((bytes, _)) => bytes,
            Err(error) => {
                drop(output);
                storage::remove_partial(&partial);
                return Err(error);
            }
        };
        if output.sync_all().is_err() {
            drop(output);
            storage::remove_partial(&partial);
            return Err(RequestError::StorageUnavailable);
        }
        drop(output);
        let published = match storage::publish_received_file(
            &destination,
            &partial,
            &root,
            &storage::final_name(&item),
            item.mime_type.as_deref(),
        ) {
            Ok(file_path) => file_path,
            Err(_) => {
                storage::remove_partial(&partial);
                return Err(RequestError::StorageUnavailable);
            }
        };
        storage::remove_partial(&partial);
        if let Err(error) = inbox.complete_upload(session, token, recipient, file, received_bytes) {
            storage::remove_published_file(&published);
            return Err(error);
        }
        upload_guard.disarm();
        acknowledgements.push(UploadAck {
            protocol_version: TRANSFER_VERSION,
            request_id: session,
            file_id: file,
            received_bytes,
        });
    }
    if consumed != body_length {
        return Err(RequestError::InvalidRequest);
    }
    Ok(BatchUploadAck {
        protocol_version: TRANSFER_VERSION,
        request_id: session,
        files: acknowledgements,
    })
}

struct UploadGuard<'a> {
    inbox: &'a Inbox,
    session: Uuid,
    token: Uuid,
    recipient: Uuid,
    file: u64,
    armed: bool,
}

impl<'a> UploadGuard<'a> {
    fn new(inbox: &'a Inbox, session: Uuid, token: Uuid, recipient: Uuid, file: u64) -> Self {
        Self {
            inbox,
            session,
            token,
            recipient,
            file,
            armed: true,
        }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for UploadGuard<'_> {
    fn drop(&mut self) {
        if self.armed {
            self.inbox
                .fail_upload(self.session, self.token, self.recipient, self.file);
        }
    }
}

fn parse_batch_route(start: &str) -> Result<Uuid, RequestError> {
    let mut parts = start.split_ascii_whitespace();
    if parts.next() != Some("PUT") || parts.next().is_none() || parts.next() != Some("HTTP/1.1") {
        return Err(RequestError::InvalidRequest);
    }
    let path = start
        .split_ascii_whitespace()
        .nth(1)
        .ok_or(RequestError::InvalidRequest)?;
    let mut segments = path.split('/');
    if segments.next() != Some("")
        || segments.next() != Some("v1")
        || segments.next() != Some("transfer")
    {
        return Err(RequestError::InvalidRequest);
    }
    let session = segments
        .next()
        .and_then(|value| Uuid::parse_str(value).ok())
        .filter(|value| !value.is_nil())
        .ok_or(RequestError::InvalidRequest)?;
    if segments.next() != Some("batch") || segments.next().is_some() {
        return Err(RequestError::InvalidRequest);
    }
    Ok(session)
}

fn parse_route(start: &str) -> Result<(Uuid, u64), RequestError> {
    let mut parts = start.split_ascii_whitespace();
    if parts.next() != Some("PUT") || parts.next().is_none() || parts.next() != Some("HTTP/1.1") {
        return Err(RequestError::InvalidRequest);
    }
    let path = start
        .split_ascii_whitespace()
        .nth(1)
        .ok_or(RequestError::InvalidRequest)?;
    let mut segments = path.split('/');
    if segments.next() != Some("")
        || segments.next() != Some("v1")
        || segments.next() != Some("transfer")
    {
        return Err(RequestError::InvalidRequest);
    }
    let session = segments
        .next()
        .and_then(|value| Uuid::parse_str(value).ok())
        .filter(|value| !value.is_nil())
        .ok_or(RequestError::InvalidRequest)?;
    if segments.next() != Some("files") {
        return Err(RequestError::InvalidRequest);
    }
    let file = segments
        .next()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| *value != 0)
        .ok_or(RequestError::InvalidRequest)?;
    if segments.next().is_some() {
        return Err(RequestError::InvalidRequest);
    }
    Ok((session, file))
}

pub(super) fn parse_token(header: Option<&str>) -> Result<Uuid, RequestError> {
    header
        .and_then(|value| value.strip_prefix("Bearer "))
        .and_then(|value| Uuid::parse_str(value).ok())
        .filter(|value| !value.is_nil())
        .ok_or(RequestError::PolicyRejected)
}
