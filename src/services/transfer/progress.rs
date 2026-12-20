//! UI progress aggregation for one real transfer session.
use std::sync::Mutex;

use crate::{
    domain::{
        request::TransferRequest,
        transfer::{FileProgress, Progress, Status},
    },
    services::requests::Inbox,
};

pub(crate) struct ProgressWriter {
    session_id: uuid::Uuid,
    snapshot: Mutex<Progress>,
    inbox: Inbox,
}

impl ProgressWriter {
    pub(crate) fn new(request: &TransferRequest, inbox: Inbox) -> Self {
        Self {
            session_id: request.request_id,
            snapshot: Mutex::new(Progress::queued(request)),
            inbox,
        }
    }

    pub(crate) fn file(&self, id: u64, bytes: u64, speed: u64, status: Status) {
        let Ok(mut snapshot) = self.snapshot.lock() else {
            return;
        };
        if let Some(file) = snapshot.files.get_mut(&id) {
            *file = FileProgress {
                bytes,
                speed,
                status,
            };
        }
        snapshot.status = if snapshot
            .files
            .values()
            .all(|file| file.status == Status::Completed)
        {
            Status::Completed
        } else if snapshot
            .files
            .values()
            .any(|file| file.status == Status::Reconnecting)
        {
            Status::Reconnecting
        } else {
            Status::Transferring
        };
        Self::publish(&self.inbox, self.session_id, &mut snapshot);
    }

    pub(crate) fn reconnecting(&self, file_ids: &[u64]) {
        let Ok(mut snapshot) = self.snapshot.lock() else {
            return;
        };
        for file_id in file_ids {
            if let Some(file) = snapshot.files.get_mut(file_id)
                && file.status != Status::Completed
            {
                file.speed = 0;
                file.status = Status::Reconnecting;
            }
        }
        snapshot.status = Status::Reconnecting;
        Self::publish(&self.inbox, self.session_id, &mut snapshot);
    }

    pub(crate) fn fail_incomplete(&self, error: crate::domain::request::RequestError) {
        let Ok(mut snapshot) = self.snapshot.lock() else {
            return;
        };
        for file in snapshot.files.values_mut() {
            if file.status != Status::Completed {
                file.speed = 0;
                file.status = Status::Failed;
            }
        }
        snapshot.status = if error == crate::domain::request::RequestError::ConnectionLost {
            Status::ConnectionLost
        } else {
            Status::Failed
        };
        Self::publish(&self.inbox, self.session_id, &mut snapshot);
    }

    fn publish(inbox: &Inbox, session_id: uuid::Uuid, snapshot: &mut Progress) {
        snapshot.sequence = snapshot.sequence.saturating_add(1);
        inbox.publish_progress(session_id, snapshot.clone());
    }
}
