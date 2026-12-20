use super::{Inbox, authorized_transfer, verify_sender_fingerprint};
use crate::domain::{
    request::{Decision, RequestError},
    transfer::Status,
};
use uuid::Uuid;

impl Inbox {
    pub fn fail_upload(&self, session_id: Uuid, token: Uuid, recipient: Uuid, file_id: u64) {
        let Ok(mut registry) = self.registry.lock() else {
            return;
        };
        let Ok(entry) = authorized_transfer(&mut registry, session_id, token, recipient) else {
            return;
        };
        entry.uploading.remove(&file_id);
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

    pub fn fail_transfer(
        &self,
        session_id: Uuid,
        token: Uuid,
        recipient: Uuid,
    ) -> Result<(), RequestError> {
        self.fail_transfer_authenticated(session_id, token, recipient, [0; 32])
    }

    pub fn fail_transfer_authenticated(
        &self,
        session_id: Uuid,
        token: Uuid,
        recipient: Uuid,
        sender_fingerprint: [u8; 32],
    ) -> Result<(), RequestError> {
        let mut registry = self.registry.lock().map_err(|_| RequestError::Busy)?;
        let entry = authorized_transfer(&mut registry, session_id, token, recipient)?;
        verify_sender_fingerprint(entry, sender_fingerprint)?;
        for (id, file) in &mut entry.progress.files {
            if file.status != Status::Completed {
                file.speed = 0;
                file.status = Status::Failed;
                entry.uploading.remove(id);
            }
        }
        entry.progress.status = Status::Failed;
        entry.progress.sequence = entry.progress.sequence.saturating_add(1);
        let event = entry.progress.clone();
        drop(registry);
        self.publish_progress(session_id, event);
        Ok(())
    }

    pub fn cancel_transfer_authenticated(
        &self,
        session_id: Uuid,
        token: Uuid,
        recipient: Uuid,
        sender_fingerprint: [u8; 32],
    ) -> Result<(), RequestError> {
        let mut registry = self.registry.lock().map_err(|_| RequestError::Busy)?;
        let entry = registry
            .recent
            .get_mut(&session_id)
            .ok_or(RequestError::Expired)?;
        if entry.request.response_token != token || entry.request.recipient_id != recipient {
            return Err(RequestError::PolicyRejected);
        }
        verify_sender_fingerprint(entry, sender_fingerprint)?;
        entry.decision = Decision::Cancelled;
        entry.uploading.clear();
        entry.progress.status = Status::Cancelled;
        entry.progress.sequence = entry.progress.sequence.saturating_add(1);
        let event = entry.progress.clone();
        drop(registry);
        super::persistence::remove(session_id);
        self.publish_progress(session_id, event);
        Ok(())
    }
}
