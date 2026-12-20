//! Bounded, idempotent large-file segment state shared by authenticated receivers.
use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Seek},
    path::PathBuf,
    sync::{Arc, Mutex},
};

use uuid::Uuid;

use crate::{
    domain::request::{RequestError, RequestItem, TransferRequest},
    services::{
        settings::ReceiveDestination,
        transfer::protocol::{MAX_FILE_BYTES, SegmentFileStatus},
    },
};

pub(crate) const MIN_SEGMENTED_FILE_BYTES: u64 = 128 * 1024 * 1024;
pub(crate) const MIN_SEGMENT_BYTES: u64 = 8 * 1024 * 1024;
pub(crate) const DEFAULT_SEGMENT_BYTES: u64 = 16 * 1024 * 1024;
pub(crate) const MAX_SEGMENT_BYTES: u64 = 32 * 1024 * 1024;
pub(crate) const MAX_SEGMENT_COUNT: u32 = 131_072;

type SegmentKey = (Uuid, u64);
pub(crate) type SharedSegmentFile = Arc<Mutex<SegmentFile>>;

#[derive(Clone, Default)]
pub(crate) struct SegmentRegistry(Arc<Mutex<HashMap<SegmentKey, SharedSegmentFile>>>);

pub(crate) struct SegmentFile {
    pub session_id: Uuid,
    pub file_size: u64,
    pub segment_size: u64,
    pub file_hash: [u8; 32],
    pub completed: Vec<bool>,
    pub in_flight: Vec<u64>,
    pub segment_locks: Vec<Arc<Mutex<()>>>,
    pub reported_bytes: u64,
    pub finalizing: bool,
    pub partial_path: PathBuf,
    pub writer: Arc<Mutex<Option<File>>>,
    pub checkpoint_path: PathBuf,
    pub checkpoint: Arc<Mutex<Option<File>>>,
    pub item: RequestItem,
    pub destination: ReceiveDestination,
    pub root: PathBuf,
}

impl SegmentRegistry {
    pub(crate) fn restore_for_request(
        &self,
        request: &TransferRequest,
        destination: &ReceiveDestination,
        root: PathBuf,
    ) -> Result<(), RequestError> {
        for item in &request.items {
            let Some(file_size) = item
                .size_bytes
                .filter(|size| *size >= MIN_SEGMENTED_FILE_BYTES)
            else {
                continue;
            };
            if item.kind == "directory" {
                continue;
            }
            let manifest = crate::services::transfer::storage::segment_checkpoint_manifest(
                &root,
                request.request_id,
                item.id,
                file_size,
            )
            .map_err(|_| RequestError::StorageUnavailable)?;
            let Some((segment_size, file_hash)) = manifest else {
                continue;
            };
            let item = item.clone();
            let destination = destination.clone();
            let root = root.clone();
            self.get_or_create(request.request_id, item.id, move || {
                create_file_state(
                    request.request_id,
                    item.id,
                    file_size,
                    segment_size,
                    file_hash,
                    item,
                    destination,
                    root,
                )
            })?;
        }
        Ok(())
    }

    pub(crate) fn get_or_create(
        &self,
        session: Uuid,
        file_id: u64,
        create: impl FnOnce() -> Result<SegmentFile, RequestError>,
    ) -> Result<SharedSegmentFile, RequestError> {
        let mut files = self.0.lock().map_err(|_| RequestError::Busy)?;
        if let Some(file) = files.get(&(session, file_id)) {
            return Ok(file.clone());
        }
        let file = Arc::new(Mutex::new(create()?));
        files.insert((session, file_id), file.clone());
        Ok(file)
    }

    pub(crate) fn remove(&self, session: Uuid, file_id: u64) {
        let file = self
            .0
            .lock()
            .ok()
            .and_then(|mut files| files.remove(&(session, file_id)));
        let Some(file) = file else { return };
        if let Ok(state) = file.lock() {
            if let Ok(mut writer) = state.writer.lock() {
                writer.take();
            }
            if let Ok(mut checkpoint) = state.checkpoint.lock() {
                checkpoint.take();
            }
            crate::services::transfer::storage::remove_partial(&state.checkpoint_path);
        }
    }

    pub(crate) fn remove_session(&self, session: Uuid) {
        let removed = self.0.lock().map(|mut files| {
            let keys = files
                .keys()
                .filter(|(request_id, _)| *request_id == session)
                .copied()
                .collect::<Vec<_>>();
            keys.into_iter()
                .filter_map(|key| files.remove(&key))
                .collect::<Vec<_>>()
        });
        let Ok(removed) = removed else {
            return;
        };
        for file in removed {
            if let Ok(state) = file.lock() {
                if let Ok(mut writer) = state.writer.lock() {
                    writer.take();
                }
                if let Ok(mut checkpoint) = state.checkpoint.lock() {
                    checkpoint.take();
                }
                crate::services::transfer::storage::remove_partial(&state.partial_path);
                crate::services::transfer::storage::remove_checkpoint(
                    state.session_id,
                    state.item.id,
                    &state.root,
                );
            }
        }
    }

    pub(crate) fn status(&self, session: Uuid) -> Result<Vec<SegmentFileStatus>, RequestError> {
        let files = self.0.lock().map_err(|_| RequestError::Busy)?;
        let mut status = files
            .iter()
            .filter(|((request_id, _), _)| *request_id == session)
            .filter_map(|((_, file_id), file)| {
                let file = file.lock().ok()?;
                if file.finalizing {
                    return None;
                }
                Some(SegmentFileStatus {
                    file_id: *file_id,
                    file_size: file.file_size,
                    segment_size: file.segment_size,
                    file_hash: file.file_hash,
                    completed_segments: file
                        .completed
                        .iter()
                        .enumerate()
                        .filter_map(|(index, completed)| completed.then_some(index as u32))
                        .collect(),
                })
            })
            .collect::<Vec<_>>();
        status.sort_by_key(|file| file.file_id);
        Ok(status)
    }
}

pub(crate) fn validate_manifest(file_size: u64, segment_size: u64, count: usize) -> bool {
    if !(MIN_SEGMENTED_FILE_BYTES..=MAX_FILE_BYTES).contains(&file_size)
        || !(MIN_SEGMENT_BYTES..=MAX_SEGMENT_BYTES).contains(&segment_size)
    {
        return false;
    }
    let Some(expected_count) = file_size
        .checked_add(segment_size - 1)
        .map(|value| value / segment_size)
    else {
        return false;
    };
    expected_count == count as u64 && count <= MAX_SEGMENT_COUNT as usize
}

// Keep authenticated manifest fields explicit rather than hiding them in a generic context.
#[allow(clippy::too_many_arguments)]
pub(crate) fn create_file_state(
    session: Uuid,
    file_id: u64,
    file_size: u64,
    segment_size: u64,
    file_hash: [u8; 32],
    item: RequestItem,
    destination: ReceiveDestination,
    root: PathBuf,
) -> Result<SegmentFile, RequestError> {
    let count = file_size
        .checked_add(segment_size.saturating_sub(1))
        .ok_or(RequestError::InvalidRequest)?
        / segment_size.max(1);
    if !validate_manifest(file_size, segment_size, count as usize) {
        return Err(RequestError::InvalidRequest);
    }
    let count = count as u32;
    let (partial_path, mut writer) =
        crate::services::transfer::storage::open_or_create_temp(&root, session, file_id, file_size)
            .map_err(|_| RequestError::StorageUnavailable)?;
    let checkpoint_path =
        crate::services::transfer::storage::checkpoint_path(&root, session, file_id);
    let (mut checkpoint, mut hashes) =
        match crate::services::transfer::storage::open_segment_checkpoint(
            &root,
            session,
            file_id,
            file_size,
            segment_size,
            file_hash,
            count,
        ) {
            Ok((_, checkpoint, hashes)) => (checkpoint, hashes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                crate::services::transfer::storage::create_segment_checkpoint(
                    &root,
                    session,
                    file_id,
                    file_size,
                    segment_size,
                    file_hash,
                    count,
                )
                .map(|(_, checkpoint)| (checkpoint, vec![None; count as usize]))
                .map_err(|_| RequestError::StorageUnavailable)?
            }
            Err(_) => {
                drop(writer);
                crate::services::transfer::storage::remove_partial(&partial_path);
                crate::services::transfer::storage::remove_partial(&checkpoint_path);
                writer = crate::services::transfer::storage::create_temp(&root, session, file_id)
                    .map_err(|_| RequestError::StorageUnavailable)?
                    .1;
                writer
                    .set_len(file_size)
                    .map_err(|_| RequestError::StorageUnavailable)?;
                let (_, checkpoint) =
                    crate::services::transfer::storage::create_segment_checkpoint(
                        &root,
                        session,
                        file_id,
                        file_size,
                        segment_size,
                        file_hash,
                        count,
                    )
                    .map_err(|_| RequestError::StorageUnavailable)?;
                (checkpoint, vec![None; count as usize])
            }
        };
    let mut completed = vec![false; count as usize];
    let mut in_flight = vec![0; count as usize];
    for (index, expected) in hashes.iter_mut().enumerate() {
        let Some(expected_hash) = expected else {
            continue;
        };
        let offset = index as u64 * segment_size;
        let length = (file_size - offset).min(segment_size);
        let mut remaining = length;
        let mut hasher = blake3::Hasher::new();
        let mut buffer = [0_u8; 256 * 1024];
        writer
            .seek(std::io::SeekFrom::Start(offset))
            .map_err(|_| RequestError::StorageUnavailable)?;
        while remaining > 0 {
            let requested = remaining.min(buffer.len() as u64) as usize;
            let read = writer
                .read(&mut buffer[..requested])
                .map_err(|_| RequestError::StorageUnavailable)?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            remaining -= read as u64;
        }
        if remaining == 0 && hasher.finalize().as_bytes() == expected_hash {
            completed[index] = true;
            in_flight[index] = length;
        } else {
            *expected = None;
            crate::services::transfer::storage::clear_checkpoint_segment(
                &mut checkpoint,
                index as u32,
                count,
            )
            .map_err(|_| RequestError::StorageUnavailable)?;
        }
    }
    let reported_bytes = in_flight.iter().sum();
    writer
        .seek(std::io::SeekFrom::Start(0))
        .map_err(|_| RequestError::StorageUnavailable)?;
    Ok(SegmentFile {
        session_id: session,
        file_size,
        segment_size,
        file_hash,
        completed,
        in_flight,
        segment_locks: (0..count).map(|_| Arc::new(Mutex::new(()))).collect(),
        reported_bytes,
        finalizing: false,
        partial_path,
        writer: Arc::new(Mutex::new(Some(writer))),
        checkpoint_path,
        checkpoint: Arc::new(Mutex::new(Some(checkpoint))),
        item,
        destination,
        root,
    })
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        io::{Seek, SeekFrom, Write},
    };

    use super::{SegmentRegistry, create_file_state};
    use crate::{
        domain::request::{RequestItem, TransferRequest, VERSION},
        services::settings::ReceiveDestination,
    };

    #[test]
    fn verified_segments_survive_registry_reconstruction() {
        let root = std::env::temp_dir().join(format!("dosend-segments-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let session = uuid::Uuid::new_v4();
        let file_id = 7;
        let file_size = 128 * 1024 * 1024;
        let segment_size = 8 * 1024 * 1024;
        let bytes = vec![0x5a; segment_size as usize];
        let segment_hash = *blake3::hash(&bytes).as_bytes();
        let file_hash = [3; 32];
        let item = RequestItem {
            id: file_id,
            name: "large.bin".into(),
            kind: "file".into(),
            size_bytes: Some(file_size),
            mime_type: None,
        };
        let state = create_file_state(
            session,
            file_id,
            file_size,
            segment_size,
            file_hash,
            item.clone(),
            ReceiveDestination::Default,
            root.clone(),
        )
        .unwrap();
        {
            let mut writer = state.writer.lock().unwrap();
            let writer = writer.as_mut().unwrap();
            writer.seek(SeekFrom::Start(0)).unwrap();
            writer.write_all(&bytes).unwrap();
            writer.sync_data().unwrap();
        }
        {
            let mut checkpoint = state.checkpoint.lock().unwrap();
            crate::services::transfer::storage::checkpoint_segment(
                checkpoint.as_mut().unwrap(),
                0,
                (file_size / segment_size) as u32,
                segment_hash,
            )
            .unwrap();
        }
        drop(state);

        let destination = ReceiveDestination::Default;
        let request = TransferRequest {
            protocol_version: VERSION,
            request_id: session,
            response_token: uuid::Uuid::new_v4(),
            sender_id: uuid::Uuid::new_v4(),
            sender_name: "Sender".into(),
            sender_platform: "Windows".into(),
            recipient_id: uuid::Uuid::new_v4(),
            items: vec![item],
            item_count: 1,
            total_size: Some(file_size),
            expires_at_unix_ms: u64::MAX,
        };
        let registry = SegmentRegistry::default();
        registry
            .restore_for_request(&request, &destination, root.clone())
            .unwrap();
        let status = registry.status(session).unwrap();
        assert_eq!(status.len(), 1);
        assert_eq!(status[0].completed_segments, vec![0]);
        registry.remove_session(session);
        fs::remove_dir_all(root).unwrap();
    }
}
