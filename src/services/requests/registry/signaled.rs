use super::{
    AckStatus, Decision, Inbox, MAX_PER_WINDOW, MAX_RECENT, PendingRequest, Progress,
    ReceiveContext, RequestAck, RequestError, TransferRequest, VERSION,
    capture_receive_destination, persistence,
};
use std::time::{Duration, Instant};

impl Inbox {
    /// Queue Worker-authenticated metadata for the existing receive dialog.
    /// The local placeholder token is replaced by the peer's pinned direct request.
    pub fn receive_signaled(
        &self,
        request: TransferRequest,
        recipient: uuid::Uuid,
        sender_fingerprint: [u8; 32],
    ) -> Result<RequestAck, RequestError> {
        self.receive_at_authenticated(
            request,
            ReceiveContext {
                recipient,
                ip: None,
                sender_fingerprint,
                pin_verified: false,
                signaled: true,
                wall_ms: super::super::now_ms(),
                now: Instant::now(),
            },
        )
    }

    pub(super) fn receive_at_authenticated(
        &self,
        request: TransferRequest,
        context: ReceiveContext,
    ) -> Result<RequestAck, RequestError> {
        request.validate(context.recipient, context.wall_ms)?;
        let receive_destination = capture_receive_destination()?;
        let mut registry = self.registry.lock().map_err(|_| RequestError::Busy)?;
        registry
            .recent
            .retain(|_, entry| entry.expires > context.now);
        registry
            .rates
            .retain(|_, (start, _)| context.now.duration_since(*start) < super::RATE_WINDOW);
        if let Some(ip) = context.ip {
            if !registry.rates.contains_key(&ip) && registry.rates.len() >= super::MAX_SOURCES {
                return Err(RequestError::Busy);
            }
            let rate = registry.rates.entry(ip).or_insert((context.now, 0));
            if rate.1 >= MAX_PER_WINDOW {
                return Err(RequestError::Busy);
            }
            rate.1 += 1;
        }

        let id = request.request_id;
        if let Some(previous) = registry.recent.get(&id) {
            if previous.sender_fingerprint != context.sender_fingerprint {
                return Err(RequestError::InvalidRequest);
            }
            if previous.request == request {
                return Ok(duplicate_ack(id));
            }
            if !same_signaled_metadata(&previous.request, &request) {
                return Err(RequestError::InvalidRequest);
            }
            if context.signaled {
                return Ok(duplicate_ack(id));
            }
            if !previous.signaled {
                return Err(RequestError::InvalidRequest);
            }
            let incoming = super::super::IncomingRequest {
                request: request.clone(),
                state: crate::domain::request::RequestState::Received(id),
                receive_destination: previous.receive_destination.clone(),
                sender_fingerprint: context.sender_fingerprint,
                pin_verified: context.pin_verified,
                preview_replaced: true,
            };
            if self.events.try_send(incoming).is_err() {
                return Err(RequestError::Busy);
            }
            let Some(entry) = registry.recent.get_mut(&id) else {
                return Err(RequestError::Busy);
            };
            let old_request = entry.request.clone();
            entry.request = request;
            entry.signaled = false;
            if entry.decision == Decision::Accepted && persistence::save(entry).is_err() {
                entry.request = old_request;
                entry.signaled = true;
                return Err(RequestError::StorageUnavailable);
            }
            return Ok(duplicate_ack(id));
        }
        if registry.recent.len() >= MAX_RECENT {
            return Err(RequestError::Busy);
        }
        let remaining = Duration::from_millis(
            request
                .expires_at_unix_ms
                .saturating_sub(context.wall_ms)
                .min(60_000),
        );
        let incoming = super::super::IncomingRequest {
            request: request.clone(),
            state: crate::domain::request::RequestState::Received(id),
            receive_destination: receive_destination.clone(),
            sender_fingerprint: context.sender_fingerprint,
            pin_verified: context.pin_verified,
            preview_replaced: false,
        };
        registry.recent.insert(
            id,
            PendingRequest {
                request,
                receive_destination,
                sender_fingerprint: context.sender_fingerprint,
                signaled: context.signaled,
                expires: context.now + remaining,
                decision: Decision::Pending,
                uploading: Default::default(),
                completed: Default::default(),
                progress: Progress::default(),
            },
        );
        if self.events.try_send(incoming).is_err() {
            registry.recent.remove(&id);
            return Err(RequestError::Busy);
        }
        Ok(RequestAck {
            protocol_version: VERSION,
            request_id: id,
            status: AckStatus::Received,
        })
    }
}

fn duplicate_ack(request_id: uuid::Uuid) -> RequestAck {
    RequestAck {
        protocol_version: VERSION,
        request_id,
        status: AckStatus::Duplicate,
    }
}

fn same_signaled_metadata(existing: &TransferRequest, incoming: &TransferRequest) -> bool {
    // The signaling service redacts names and MIME types. Bind the direct request to
    // the accepted identity, expiry and item sizes before replacing the preview.
    existing.protocol_version == incoming.protocol_version
        && existing.request_id == incoming.request_id
        && existing.sender_id == incoming.sender_id
        && existing.recipient_id == incoming.recipient_id
        && existing.expires_at_unix_ms == incoming.expires_at_unix_ms
        && existing.item_count == incoming.item_count
        && existing.total_size == incoming.total_size
        && existing.items.len() == incoming.items.len()
        && existing
            .items
            .iter()
            .zip(&incoming.items)
            .all(|(a, b)| a.id == b.id && a.kind == b.kind && a.size_bytes == b.size_bytes)
}
