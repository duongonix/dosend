use crate::domain::request::{RequestError, TransferRequest};
use crate::domain::transfer::{FileProgress, Status};
use uuid::Uuid;

use super::{Inbox, authorized_transfer, verify_sender_fingerprint};

impl Inbox {
    pub fn session_request_authenticated(
        &self,
        session_id: Uuid,
        token: Uuid,
        recipient: Uuid,
        sender_fingerprint: [u8; 32],
    ) -> Result<TransferRequest, RequestError> {
        let mut registry = self.registry.lock().map_err(|_| RequestError::Busy)?;
        let entry = authorized_transfer(&mut registry, session_id, token, recipient)?;
        verify_sender_fingerprint(entry, sender_fingerprint)?;
        Ok(entry.request.clone())
    }

    // Keep the session credentials and sender identity explicit at this auth boundary.
    #[allow(clippy::too_many_arguments)]
    pub fn segment_upload_progress_authenticated(
        &self,
        session_id: Uuid,
        token: Uuid,
        recipient: Uuid,
        sender_fingerprint: [u8; 32],
        file_id: u64,
        bytes: u64,
        speed: u64,
    ) -> Result<(), RequestError> {
        let mut registry = self.registry.lock().map_err(|_| RequestError::Busy)?;
        let entry = authorized_transfer(&mut registry, session_id, token, recipient)?;
        verify_sender_fingerprint(entry, sender_fingerprint)?;
        let item = entry
            .request
            .items
            .iter()
            .find(|item| item.id == file_id)
            .ok_or(RequestError::InvalidRequest)?;
        if item.kind == "directory" || item.size_bytes.is_some_and(|size| bytes > size) {
            return Err(RequestError::InvalidRequest);
        }
        if let Some(file) = entry.progress.files.get_mut(&file_id)
            && bytes >= file.bytes
        {
            *file = FileProgress {
                bytes,
                speed,
                status: Status::Transferring,
            };
        }
        entry.progress.status = Status::Transferring;
        entry.progress.sequence = entry.progress.sequence.saturating_add(1);
        let event = entry.progress.clone();
        drop(registry);
        self.publish_progress(session_id, event);
        Ok(())
    }

    pub fn fail_segmented_upload_authenticated(
        &self,
        session_id: Uuid,
        token: Uuid,
        recipient: Uuid,
        sender_fingerprint: [u8; 32],
        file_id: u64,
    ) {
        let Ok(mut registry) = self.registry.lock() else {
            return;
        };
        let Ok(entry) = authorized_transfer(&mut registry, session_id, token, recipient) else {
            return;
        };
        if verify_sender_fingerprint(entry, sender_fingerprint).is_err()
            || !entry.request.items.iter().any(|item| item.id == file_id)
            || entry.completed.contains(&file_id)
        {
            return;
        }
        if let Some(file) = entry.progress.files.get_mut(&file_id) {
            file.speed = 0;
            file.status = Status::Failed;
        }
        entry.progress.status = Status::Failed;
        entry.progress.sequence = entry.progress.sequence.saturating_add(1);
        let event = entry.progress.clone();
        drop(registry);
        self.publish_progress(session_id, event);
    }
}
