use super::IncomingRequest;
use crate::domain::request::{
    AckStatus, Decision, DecisionQuery, DecisionResponse, RequestAck, RequestError,
    TransferRequest, VERSION,
};
use crate::domain::transfer::{FileProgress, Progress, ProgressEvent, Status};
use crate::services::settings::ReceiveDestination;
use std::{
    collections::{HashMap, HashSet},
    net::IpAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use uuid::Uuid;

mod failures;
mod persistence;
mod progress;
mod segments;
mod signaled;
mod status;

const MAX_RECENT: usize = 128;
const MAX_SOURCES: usize = 64;
const RATE_WINDOW: Duration = Duration::from_secs(10);
const MAX_PER_WINDOW: u8 = 8;
const TRANSFER_LIFETIME: Duration = Duration::from_secs(24 * 60 * 60);

struct PendingRequest {
    request: TransferRequest,
    receive_destination: ReceiveDestination,
    sender_fingerprint: [u8; 32],
    signaled: bool,
    expires: Instant,
    decision: Decision,
    uploading: HashSet<u64>,
    completed: HashSet<u64>,
    progress: Progress,
}

#[derive(Default)]
struct Registry {
    recent: HashMap<Uuid, PendingRequest>,
    rates: HashMap<IpAddr, (Instant, u8)>,
}

struct ReceiveContext {
    recipient: Uuid,
    ip: Option<IpAddr>,
    sender_fingerprint: [u8; 32],
    pin_verified: bool,
    signaled: bool,
    wall_ms: u64,
    now: Instant,
}

#[derive(Clone)]
pub struct Inbox {
    registry: Arc<Mutex<Registry>>,
    events: flume::Sender<IncomingRequest>,
    progress_events: flume::Sender<ProgressEvent>,
    progress_receiver: flume::Receiver<ProgressEvent>,
    progress_publish: Arc<Mutex<()>>,
}

impl Inbox {
    pub fn new() -> (Self, flume::Receiver<IncomingRequest>) {
        let (events, receiver) = flume::bounded(8);
        let (progress_events, progress_receiver) = flume::bounded(64);
        #[cfg(test)]
        let registry = Registry::default();
        #[cfg(not(test))]
        let registry = Registry {
            recent: persistence::restore(),
            rates: HashMap::new(),
        };
        (
            Self {
                registry: Arc::new(Mutex::new(registry)),
                events,
                progress_events,
                progress_receiver,
                progress_publish: Arc::new(Mutex::new(())),
            },
            receiver,
        )
    }

    pub fn receive(
        &self,
        request: TransferRequest,
        recipient: Uuid,
        ip: IpAddr,
    ) -> Result<RequestAck, RequestError> {
        self.receive_authenticated(request, recipient, ip, [0; 32])
    }

    pub fn receive_authenticated(
        &self,
        request: TransferRequest,
        recipient: Uuid,
        ip: IpAddr,
        sender_fingerprint: [u8; 32],
    ) -> Result<RequestAck, RequestError> {
        self.receive_authenticated_with_pin(request, recipient, ip, sender_fingerprint, false)
    }

    pub fn receive_authenticated_with_pin(
        &self,
        request: TransferRequest,
        recipient: Uuid,
        ip: IpAddr,
        sender_fingerprint: [u8; 32],
        pin_verified: bool,
    ) -> Result<RequestAck, RequestError> {
        self.receive_at_authenticated(
            request,
            ReceiveContext {
                recipient,
                ip: Some(ip),
                sender_fingerprint,
                pin_verified,
                signaled: false,
                wall_ms: super::now_ms(),
                now: Instant::now(),
            },
        )
    }

    #[cfg(test)]
    fn receive_at(
        &self,
        request: TransferRequest,
        recipient: Uuid,
        ip: IpAddr,
        wall_ms: u64,
        now: Instant,
    ) -> Result<RequestAck, RequestError> {
        self.receive_at_authenticated(
            request,
            ReceiveContext {
                recipient,
                ip: Some(ip),
                sender_fingerprint: [0; 32],
                pin_verified: false,
                signaled: false,
                wall_ms,
                now,
            },
        )
    }

    pub fn status(
        &self,
        query: &DecisionQuery,
        recipient: Uuid,
        cancel: bool,
    ) -> Result<DecisionResponse, RequestError> {
        self.status_authenticated(query, recipient, cancel, [0; 32])
    }

    pub fn status_authenticated(
        &self,
        query: &DecisionQuery,
        recipient: Uuid,
        cancel: bool,
        sender_fingerprint: [u8; 32],
    ) -> Result<DecisionResponse, RequestError> {
        query.validate()?;
        let mut registry = self.registry.lock().map_err(|_| RequestError::Busy)?;
        let entry = registry
            .recent
            .get_mut(&query.request_id)
            .ok_or(RequestError::Expired)?;
        if entry.request.response_token != query.response_token
            || entry.request.recipient_id != recipient
            || (entry.sender_fingerprint != [0; 32]
                && entry.sender_fingerprint != sender_fingerprint)
        {
            return Err(RequestError::PolicyRejected);
        }
        if entry.expires <= Instant::now()
            || (entry.decision == Decision::Pending
                && entry.request.expires_at_unix_ms <= super::now_ms())
        {
            return Err(RequestError::Expired);
        }
        if cancel && entry.decision == Decision::Pending {
            entry.decision = Decision::Cancelled;
        }
        Ok(DecisionResponse {
            protocol_version: VERSION,
            request_id: query.request_id,
            decision: entry.decision,
        })
    }

    /// Internal liveness check for the receiver UI; remote callers must use authenticated status.
    pub(crate) fn is_pending_locally(&self, request: &TransferRequest) -> bool {
        let Ok(registry) = self.registry.lock() else {
            // Keep the dialog visible on a poisoned lock; the request TTL will dismiss it.
            return true;
        };
        let Some(entry) = registry.recent.get(&request.request_id) else {
            return false;
        };
        entry.request.response_token == request.response_token
            && entry.request.recipient_id == request.recipient_id
            && entry.decision == Decision::Pending
            && entry.expires > Instant::now()
            && entry.request.expires_at_unix_ms > super::now_ms()
    }

    /// Called only by this receiver's explicit in-app decision action.
    pub fn decide(&self, id: Uuid, decision: Decision) -> Result<TransferRequest, RequestError> {
        if !matches!(
            decision,
            Decision::Accepted | Decision::Rejected | Decision::Cancelled
        ) {
            return Err(RequestError::InvalidRequest);
        }
        // Destination changes made while this request was waiting apply to this newly accepted
        // session. Active sessions keep the immutable destination stored at acceptance.
        let receive_destination = if decision == Decision::Accepted {
            Some(capture_receive_destination()?)
        } else {
            None
        };
        let mut registry = self.registry.lock().map_err(|_| RequestError::Busy)?;
        let entry = registry.recent.get_mut(&id).ok_or(RequestError::Expired)?;
        if entry.expires <= Instant::now() || entry.request.expires_at_unix_ms <= super::now_ms() {
            return Err(RequestError::Expired);
        }
        if entry.decision != Decision::Pending {
            return Err(RequestError::Cancelled);
        }
        let previous_destination = entry.receive_destination.clone();
        let previous_expiration = entry.expires;
        let previous_progress = entry.progress.clone();
        entry.decision = decision;
        if decision == Decision::Accepted {
            if let Some(destination) = receive_destination {
                entry.receive_destination = destination;
            }
            entry.expires = Instant::now() + TRANSFER_LIFETIME;
            entry.progress = Progress::queued(&entry.request);
            if persistence::save(entry).is_err() {
                entry.decision = Decision::Pending;
                entry.receive_destination = previous_destination;
                entry.expires = previous_expiration;
                entry.progress = previous_progress;
                return Err(RequestError::StorageUnavailable);
            }
        } else {
            persistence::remove(id);
        }
        Ok(entry.request.clone())
    }

    pub fn cancel_all_active(&self) {
        let Ok(mut registry) = self.registry.lock() else {
            return;
        };
        let mut updates = Vec::new();
        let mut remove_sessions = Vec::new();
        for (id, entry) in &mut registry.recent {
            if matches!(entry.decision, Decision::Pending | Decision::Accepted) {
                if entry.decision == Decision::Pending || entry.signaled {
                    entry.decision = Decision::Cancelled;
                    remove_sessions.push(*id);
                } else {
                    // A stopped local listener interrupts an accepted session but keeps its
                    // authorization and verified file checkpoints for an explicit resume.
                    entry.uploading.clear();
                    for file in entry.progress.files.values_mut() {
                        if file.status != Status::Completed {
                            file.speed = 0;
                            file.status = Status::Failed;
                        }
                    }
                }
                entry.progress.status = if entry.decision == Decision::Accepted {
                    Status::Failed
                } else {
                    Status::Cancelled
                };
                entry.progress.sequence = entry.progress.sequence.saturating_add(1);
                updates.push((*id, entry.progress.clone()));
            }
        }
        drop(registry);
        for id in remove_sessions {
            persistence::remove(id);
        }
        for (id, progress) in updates {
            self.publish_progress(id, progress);
        }
    }

    pub fn session_receive_destination(
        &self,
        session_id: Uuid,
        token: Uuid,
        recipient: Uuid,
    ) -> Result<ReceiveDestination, RequestError> {
        let registry = self.registry.lock().map_err(|_| RequestError::Busy)?;
        let entry = registry
            .recent
            .get(&session_id)
            .ok_or(RequestError::Expired)?;
        if entry.request.response_token != token || entry.request.recipient_id != recipient {
            return Err(RequestError::PolicyRejected);
        }
        Ok(entry.receive_destination.clone())
    }

    pub fn begin_upload(
        &self,
        session_id: uuid::Uuid,
        token: uuid::Uuid,
        recipient: uuid::Uuid,
        file_id: u64,
        bytes: u64,
    ) -> Result<TransferRequest, RequestError> {
        self.begin_upload_authenticated(session_id, token, recipient, file_id, bytes, [0; 32])
    }

    pub fn begin_upload_authenticated(
        &self,
        session_id: uuid::Uuid,
        token: Uuid,
        recipient: Uuid,
        file_id: u64,
        bytes: u64,
        sender_fingerprint: [u8; 32],
    ) -> Result<TransferRequest, RequestError> {
        let mut registry = self.registry.lock().map_err(|_| RequestError::Busy)?;
        let entry = authorized_transfer(&mut registry, session_id, token, recipient)?;
        verify_sender_fingerprint(entry, sender_fingerprint)?;
        let item = entry
            .request
            .items
            .iter()
            .find(|item| item.id == file_id)
            .ok_or(RequestError::InvalidRequest)?;
        if item.kind == "directory" {
            return Err(RequestError::UnsupportedStorage);
        }
        if bytes > crate::services::transfer::protocol::MAX_FILE_BYTES
            || item.size_bytes.is_some_and(|expected| expected != bytes)
        {
            return Err(RequestError::InvalidRequest);
        }
        if entry.completed.contains(&file_id) || !entry.uploading.insert(file_id) {
            return Err(RequestError::Busy);
        }
        if let Some(file) = entry.progress.files.get_mut(&file_id) {
            file.status = Status::Transferring;
            file.speed = 0;
        }
        entry.progress.status = Status::Transferring;
        entry.progress.sequence = entry.progress.sequence.saturating_add(1);
        let event = entry.progress.clone();
        let request = entry.request.clone();
        drop(registry);
        self.publish_progress(session_id, event);
        Ok(request)
    }

    pub fn upload_progress(
        &self,
        session_id: uuid::Uuid,
        token: uuid::Uuid,
        recipient: uuid::Uuid,
        file_id: u64,
        bytes: u64,
        speed: u64,
    ) -> Result<(), RequestError> {
        let mut registry = self.registry.lock().map_err(|_| RequestError::Busy)?;
        let entry = authorized_transfer(&mut registry, session_id, token, recipient)?;
        let item = entry
            .request
            .items
            .iter()
            .find(|item| item.id == file_id)
            .ok_or(RequestError::InvalidRequest)?;
        if !entry.uploading.contains(&file_id) || item.size_bytes.is_some_and(|size| bytes > size) {
            return Err(RequestError::InvalidRequest);
        }
        if let Some(file) = entry.progress.files.get_mut(&file_id) {
            file.bytes = bytes;
            file.speed = speed;
            file.status = Status::Transferring;
        }
        entry.progress.status = Status::Transferring;
        entry.progress.sequence = entry.progress.sequence.saturating_add(1);
        let event = entry.progress.clone();
        drop(registry);
        self.publish_progress(session_id, event);
        Ok(())
    }

    pub fn complete_upload(
        &self,
        session_id: uuid::Uuid,
        token: uuid::Uuid,
        recipient: uuid::Uuid,
        file_id: u64,
        bytes: u64,
    ) -> Result<(), RequestError> {
        let mut registry = self.registry.lock().map_err(|_| RequestError::Busy)?;
        let entry = authorized_transfer(&mut registry, session_id, token, recipient)?;
        let item = entry
            .request
            .items
            .iter()
            .find(|item| item.id == file_id)
            .ok_or(RequestError::InvalidRequest)?;
        if !entry.uploading.remove(&file_id) || item.size_bytes.is_some_and(|size| size != bytes) {
            return Err(RequestError::InvalidRequest);
        }
        let previous_progress = entry.progress.clone();
        entry.completed.insert(file_id);
        if let Some(file) = entry.progress.files.get_mut(&file_id) {
            *file = FileProgress {
                bytes,
                speed: 0,
                status: Status::Completed,
            };
        }
        entry.progress.status = if entry.completed.len() == entry.request.items.len() {
            Status::Completed
        } else {
            Status::Transferring
        };
        entry.progress.sequence = entry.progress.sequence.saturating_add(1);
        if persistence::save(entry).is_err() {
            entry.completed.remove(&file_id);
            entry.uploading.insert(file_id);
            entry.progress = previous_progress;
            return Err(RequestError::StorageUnavailable);
        }
        let event = entry.progress.clone();
        drop(registry);
        self.publish_progress(session_id, event);
        Ok(())
    }
}

fn verify_sender_fingerprint(
    entry: &PendingRequest,
    sender_fingerprint: [u8; 32],
) -> Result<(), RequestError> {
    if entry.sender_fingerprint != [0; 32] && entry.sender_fingerprint != sender_fingerprint {
        return Err(RequestError::PolicyRejected);
    }
    Ok(())
}

fn capture_receive_destination() -> Result<ReceiveDestination, RequestError> {
    #[cfg(test)]
    {
        Ok(ReceiveDestination::Default)
    }
    #[cfg(not(test))]
    {
        let destination = crate::services::settings::load().receive.destination;
        crate::services::transfer::storage::validate_destination(&destination).map_err(|error| {
            match error.kind() {
                std::io::ErrorKind::Unsupported => RequestError::UnsupportedStorage,
                _ => RequestError::StorageUnavailable,
            }
        })
    }
}

fn authorized_transfer(
    registry: &mut Registry,
    session_id: uuid::Uuid,
    token: uuid::Uuid,
    recipient: uuid::Uuid,
) -> Result<&mut PendingRequest, RequestError> {
    let entry = registry
        .recent
        .get_mut(&session_id)
        .ok_or(RequestError::Expired)?;
    if entry.request.response_token != token || entry.request.recipient_id != recipient {
        return Err(RequestError::PolicyRejected);
    }
    if entry.decision != Decision::Accepted {
        return Err(RequestError::PolicyRejected);
    }
    if entry.expires <= Instant::now() {
        return Err(RequestError::Expired);
    }
    Ok(entry)
}

#[cfg(test)]
#[path = "registry/tests.rs"]
mod tests;
