use super::AppState;
use crate::{
    domain::request::{Decision, RequestError},
    services::{cloudflare::SignaledTransferRequest, requests::Inbox},
};
use nsh_core::prelude::*;

pub(super) fn install(state: AppState, owner: Owner, inbox: Inbox) {
    effect(move || {
        let queued = state.remote_transfer_request_commands.get();
        if queued.is_empty() {
            return;
        }
        state.remote_transfer_request_commands.set(Vec::new());
        for signaled in queued {
            // PIN-protected requests must arrive over the authenticated direct challenge path.
            if state
                .settings
                .with_untracked(|settings| settings.receive.require_pin)
            {
                continue;
            }
            let inbox = inbox.clone();
            let generation = crate::services::discovery::network_generation();
            owner.run(|| {
                spawn(register_preview(state, inbox, generation, signaled));
            });
        }
    });
}

async fn register_preview(
    state: AppState,
    inbox: Inbox,
    generation: u64,
    signaled: SignaledTransferRequest,
) {
    if !matches!(
        state.network_status.get_untracked(),
        crate::app::NetworkServiceStatus::Running
    ) {
        return;
    }
    let id = signaled.request.request_id;
    let preview = signaled.clone();
    let recipient = preview.request.recipient_id;
    let receive_inbox = inbox.clone();
    let result = blocking(move || {
        receive_inbox.receive_signaled(preview.request, recipient, preview.sender_fingerprint)
    })
    .await
    .unwrap_or(Err(RequestError::Busy));
    if generation != crate::services::discovery::network_generation()
        || !matches!(
            state.network_status.get_untracked(),
            crate::app::NetworkServiceStatus::Running
        )
    {
        let inbox = inbox.clone();
        let _ = blocking(move || inbox.decide(id, Decision::Cancelled)).await;
        return;
    }
    if let Err(error) = result {
        state.clear_remote_signaling_request(id);
        log::warn!("Incoming Internet transfer preview rejected locally: {error:?}");
        if let Err(signal_error) =
            crate::services::cloudflare::decide_transfer_request(id, false).await
        {
            log::warn!("Incoming Internet transfer rejection signal failed: {signal_error}");
        }
    }
}

pub(super) fn reconcile_preview(
    state: AppState,
    incoming: &crate::services::requests::IncomingRequest,
) {
    if !incoming.preview_replaced {
        return;
    }
    state.incoming_requests.update(|queue| {
        if let Some(entry) = queue
            .iter_mut()
            .find(|entry| entry.request.request_id == incoming.request.request_id)
        {
            entry.request = incoming.request.clone();
            entry.receive_destination = incoming.receive_destination.clone();
            entry.sender_fingerprint = incoming.sender_fingerprint;
            entry.pin_verified = incoming.pin_verified;
        }
    });
    state.approved_transfer.update(|session| {
        if let Some(session) = session
            && session.receiving
            && session.request.request_id == incoming.request.request_id
        {
            session.request = incoming.request.clone();
        }
    });
}
