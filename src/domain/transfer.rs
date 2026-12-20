//! Progress snapshots belonging to a real accepted request. No simulation or timers.
use super::request::TransferRequest;
use std::collections::BTreeMap;
use uuid::Uuid;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Preparing,
    Queued,
    Transferring,
    Reconnecting,
    Paused,
    Verifying,
    ConnectionLost,
    Completed,
    Failed,
    Cancelled,
}
impl Status {
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::ConnectionLost | Self::Completed | Self::Failed | Self::Cancelled
        )
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Preparing => "transfer_screen.preparing",
            Self::Queued => "transfer_screen.queued",
            Self::Transferring => "transfer_screen.transferring",
            Self::Reconnecting => "transfer_screen.reconnecting",
            Self::Paused => "transfer_screen.paused",
            Self::Verifying => "transfer_screen.verifying",
            Self::ConnectionLost => "transfer_screen.connection_lost",
            Self::Completed => "transfer_screen.completed",
            Self::Failed => "transfer_screen.failed",
            Self::Cancelled => "transfer_screen.cancelled",
        }
    }
    pub fn active(self) -> bool {
        self == Self::Transferring
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileProgress {
    pub bytes: u64,
    pub speed: u64,
    pub status: Status,
}
impl Default for FileProgress {
    fn default() -> Self {
        Self {
            bytes: 0,
            speed: 0,
            status: Status::Queued,
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub status: Status,
    pub files: BTreeMap<u64, FileProgress>,
    pub sequence: u64,
}
impl Progress {
    pub fn queued(request: &TransferRequest) -> Self {
        Self {
            status: Status::Preparing,
            files: request
                .items
                .iter()
                .map(|item| (item.id, FileProgress::default()))
                .collect(),
            sequence: 0,
        }
    }

    pub fn bytes(&self) -> u64 {
        self.files
            .values()
            .fold(0u64, |sum, f| sum.saturating_add(f.bytes))
    }
    pub fn speed(&self) -> u64 {
        if !self.status.active() {
            return 0;
        }
        self.files
            .values()
            .filter(|f| f.status.active())
            .fold(0u64, |sum, f| sum.saturating_add(f.speed))
    }
    /// A coalesced engine snapshot; reject stale, foreign, invalid and regressing updates.
    pub fn apply(&mut self, request: &TransferRequest, next: Self) -> bool {
        if self.status.is_terminal()
            || next.sequence <= self.sequence
            || next.files.iter().any(|(id, f)| {
                let Some(item) = request.items.iter().find(|item| item.id == *id) else {
                    return true;
                };
                item.size_bytes.is_some_and(|size| f.bytes > size)
                    || self.files.get(id).is_some_and(|old| f.bytes < old.bytes)
                    || (f.status == Status::Completed
                        && item.size_bytes.is_some_and(|size| f.bytes != size))
            })
            || self.files.keys().any(|id| !next.files.contains_key(id))
        {
            return false;
        }
        if next.status == Status::Completed
            && request.items.iter().any(|item| {
                !next
                    .files
                    .get(&item.id)
                    .is_some_and(|f| f.status == Status::Completed)
            })
        {
            return false;
        }
        *self = next;
        true
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgressEvent {
    pub session_id: Uuid,
    pub progress: Progress,
}
pub fn percent(bytes: u64, total: Option<u64>, completed: bool) -> Option<u8> {
    if completed {
        return Some(100);
    }
    total.map(|total| {
        if total == 0 {
            if completed { 100 } else { 0 }
        } else {
            ((u128::from(bytes) * 100 / u128::from(total)).min(if completed { 100 } else { 99 }))
                as u8
        }
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_foreign_regressing_and_premature_completion_samples_are_rejected() {
        use crate::domain::send::{SelectedItem, SendDraft};
        let mut draft = SendDraft {
            selected_device: Some(uuid::Uuid::from_u128(2)),
            ..Default::default()
        };
        draft.items.push(SelectedItem::text("0123456789".into()));
        let request = TransferRequest::from_draft(
            &draft,
            uuid::Uuid::from_u128(1),
            "Fixture".into(),
            "Windows".into(),
            0,
        )
        .unwrap();
        let id = request.items[0].id;
        let mut progress = Progress::default();
        let mut sample = Progress {
            status: Status::Transferring,
            sequence: 1,
            ..Default::default()
        };
        sample.files.insert(
            id,
            FileProgress {
                bytes: 5,
                speed: 1,
                status: Status::Transferring,
            },
        );
        assert!(progress.apply(&request, sample.clone()));
        assert!(!progress.apply(&request, sample.clone()));
        sample.sequence = 2;
        sample.files.get_mut(&id).unwrap().bytes = 4;
        assert!(!progress.apply(&request, sample.clone()));
        sample.files.get_mut(&id).unwrap().bytes = 11;
        assert!(!progress.apply(&request, sample.clone()));
        sample.files.get_mut(&id).unwrap().bytes = 10;
        sample.status = Status::Completed;
        assert!(!progress.apply(&request, sample.clone()));
        sample.files.get_mut(&id).unwrap().status = Status::Completed;
        sample.files.insert(id + 999, FileProgress::default());
        assert!(!progress.apply(&request, sample.clone()));
        sample.files.remove(&(id + 999));
        assert!(progress.apply(&request, sample.clone()));
        sample.sequence = 3;
        sample.status = Status::Transferring;
        assert!(!progress.apply(&request, sample));
    }

    #[test]
    fn percent_is_byte_weighted_bounded_and_safe() {
        assert_eq!(percent(100, Some(1000), false), Some(10));
        assert_eq!(percent(u64::MAX, Some(u64::MAX), false), Some(99));
        assert_eq!(percent(0, Some(0), false), Some(0));
        assert_eq!(percent(0, Some(0), true), Some(100));
        assert_eq!(percent(12, None, false), None);
        assert_eq!(percent(12, None, true), Some(100));
    }
    #[test]
    fn speed_excludes_paused_and_terminal_files() {
        let mut p = Progress {
            status: Status::Transferring,
            ..Default::default()
        };
        p.files.insert(
            1,
            FileProgress {
                bytes: 10,
                speed: 25,
                status: Status::Transferring,
            },
        );
        p.files.insert(
            2,
            FileProgress {
                bytes: 90,
                speed: 75,
                status: Status::Paused,
            },
        );
        assert_eq!(p.bytes(), 100);
        assert_eq!(p.speed(), 25);
        p.status = Status::Cancelled;
        assert_eq!(p.speed(), 0);
    }
}
