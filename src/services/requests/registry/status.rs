use super::{Inbox, verify_sender_fingerprint};
use crate::{
    domain::request::RequestError,
    services::transfer::protocol::{SessionStatusAck, SessionStatusQuery, TRANSFER_VERSION},
};

impl Inbox {
    pub fn transfer_status_authenticated(
        &self,
        query: &SessionStatusQuery,
        recipient: uuid::Uuid,
        sender_fingerprint: [u8; 32],
    ) -> Result<SessionStatusAck, RequestError> {
        if query.protocol_version != TRANSFER_VERSION {
            return Err(RequestError::UnsupportedVersion);
        }
        let registry = self.registry.lock().map_err(|_| RequestError::Busy)?;
        let entry = registry
            .recent
            .get(&query.request_id)
            .ok_or(RequestError::Expired)?;
        if entry.request.response_token != query.response_token
            || entry.request.recipient_id != recipient
        {
            return Err(RequestError::PolicyRejected);
        }
        verify_sender_fingerprint(entry, sender_fingerprint)?;
        if entry.expires <= std::time::Instant::now() {
            return Err(RequestError::Expired);
        }
        let mut completed_files = entry.completed.iter().copied().collect::<Vec<_>>();
        let mut active_files = entry.uploading.iter().copied().collect::<Vec<_>>();
        completed_files.sort_unstable();
        active_files.sort_unstable();
        let completed_files = completed_files
            .into_iter()
            .filter_map(|file_id| {
                let file = entry.progress.files.get(&file_id)?;
                Some(crate::services::transfer::protocol::UploadAck {
                    protocol_version: TRANSFER_VERSION,
                    request_id: query.request_id,
                    file_id,
                    received_bytes: file.bytes,
                })
            })
            .collect();
        Ok(SessionStatusAck {
            protocol_version: TRANSFER_VERSION,
            request_id: query.request_id,
            decision: entry.decision,
            completed_files,
            active_files,
        })
    }
}
