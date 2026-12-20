use super::{AppState, NetworkServiceStatus};
use crate::services::cloudflare::SignaledTransferRequest;
use uuid::Uuid;

const SIGNAL_TTL_MS: u64 = 90_000;
const MAX_SIGNAL_EVENTS: usize = 128;

impl AppState {
    pub fn queue_signaled_transfer_request(&self, incoming: SignaledTransferRequest) {
        let request = &incoming.request;
        if !matches!(
            self.network_status.get_untracked(),
            NetworkServiceStatus::Running
        ) || self.discovery.with_untracked(|snapshot| snapshot.local.id)
            != Some(request.recipient_id)
            || request.sender_id == request.recipient_id
            || incoming.sender_fingerprint == [0; 32]
        {
            return;
        }
        let request_id = request.request_id;
        self.remote_signaling_requests.update(|requests| {
            if !requests.contains(&request_id) {
                requests.push(request_id);
                if requests.len() > MAX_SIGNAL_EVENTS {
                    requests.remove(0);
                }
            }
        });
        self.flush_pending_remote_decision(request_id);
        self.remote_transfer_request_commands.update(|queue| {
            queue.retain(|entry| {
                entry.request.expires_at_unix_ms > crate::services::requests::now_ms()
            });
            if !queue
                .iter()
                .any(|entry| entry.request.request_id == request_id)
            {
                queue.push(incoming);
                if queue.len() > MAX_SIGNAL_EVENTS {
                    queue.remove(0);
                }
            }
        });
    }

    pub fn record_remote_transfer_decision(&self, request_id: Uuid, accepted: bool) {
        if !self.is_outgoing_p2p_signaling(request_id) {
            log::warn!("Ignoring an Internet P2P decision for an untracked request");
            return;
        }
        log::info!("Recorded authenticated Internet P2P decision; accepted={accepted}");
        let now = crate::services::requests::now_ms();
        self.remote_transfer_decisions.update(|decisions| {
            decisions.retain(|(_, _, expiry)| *expiry > now);
            if let Some(entry) = decisions.iter_mut().find(|(id, _, _)| *id == request_id) {
                *entry = (request_id, accepted, now.saturating_add(SIGNAL_TTL_MS));
            } else {
                if decisions.len() >= MAX_SIGNAL_EVENTS {
                    decisions.remove(0);
                }
                decisions.push((request_id, accepted, now.saturating_add(SIGNAL_TTL_MS)));
            }
        });
    }

    pub fn remote_transfer_decision(&self, request_id: Uuid, consume: bool) -> Option<bool> {
        let now = crate::services::requests::now_ms();
        let mut result = None;
        self.remote_transfer_decisions.update(|decisions| {
            decisions.retain(|(_, _, expiry)| *expiry > now);
            if let Some(index) = decisions.iter().position(|(id, _, _)| *id == request_id) {
                result = Some(decisions[index].1);
                if consume {
                    decisions.remove(index);
                }
            }
        });
        result
    }
}
