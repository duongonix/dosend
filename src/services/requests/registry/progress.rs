use crate::domain::transfer::{Progress, ProgressEvent};
use uuid::Uuid;

use super::Inbox;

impl Inbox {
    pub fn progress_events(&self) -> flume::Receiver<ProgressEvent> {
        self.progress_receiver.clone()
    }

    pub fn publish_progress(&self, session_id: Uuid, progress: Progress) {
        let _publish = self
            .progress_publish
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut event = ProgressEvent {
            session_id,
            progress,
        };
        loop {
            match self.progress_events.try_send(event) {
                Ok(()) | Err(flume::TrySendError::Disconnected(_)) => break,
                Err(flume::TrySendError::Full(latest)) => {
                    event = latest;
                    // Progress snapshots are cumulative. Drop the oldest snapshot when full so
                    // the newest state, especially Completed/Failed, can always be delivered.
                    if self.progress_receiver.try_recv().is_err() {
                        std::thread::yield_now();
                    }
                }
            }
        }
    }
}
