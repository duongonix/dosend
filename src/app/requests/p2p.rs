use super::{AppState, Attempt};
use crate::domain::request::{RequestError, RequestState, TransferRequest};
use nsh_core::prelude::*;
use rust_i18n::t;

pub fn submit_p2p(state: AppState) {
    if state
        .request_state
        .with_untracked(RequestState::blocks_submission)
    {
        return;
    }
    if state.local_p2p_device().is_none() && !state.p2p_cleanup_ready.get_untracked() {
        state
            .send_notice
            .set(Some(t!("send.p2p_cleanup_pending").to_string()));
        return;
    }
    if !state.can_send_p2p() {
        state
            .send_notice
            .set(Some(t!("send.p2p_receiver_unavailable").to_string()));
        return;
    }
    let discovery = state.discovery.get_untracked();
    let Some(sender_id) = discovery.local.id else {
        state
            .send_notice
            .set(Some(t!("request.local_unavailable").to_string()));
        return;
    };
    let draft = state.send_draft.get_untracked();
    let local_device = state.local_p2p_device();
    let local = local_device.is_some();
    let Some(device) = local_device.or_else(|| {
        state.internet_friends.with_untracked(|friends| {
            friends
                .iter()
                .find(|device| Some(device.id) == draft.selected_device && device.available)
                .cloned()
        })
    }) else {
        return;
    };
    let request = match TransferRequest::from_draft(
        &draft,
        sender_id,
        discovery.local.name,
        discovery.local.platform,
        crate::services::requests::now_ms(),
    ) {
        Ok(request) => request,
        Err(_) => {
            state
                .send_notice
                .set(Some(t!("request.invalid_metadata").to_string()));
            return;
        }
    };
    let attempt = Attempt {
        request: request.clone(),
        device,
        sources: draft.items,
        save_history: state.settings.get_untracked().send.save_history,
        require_quic: true,
    };
    state
        .request_state
        .set(RequestState::SendingRequest(request.request_id));
    state.request_attempt.set(Some(attempt.clone()));
    state.request_visible.set(false);
    state.send_notice.set(None);
    if local {
        state.request_command.set(Some(attempt));
        return;
    }
    let network_generation = crate::services::discovery::network_generation();
    state.track_outgoing_p2p_signaling(request.request_id);
    state.p2p_cleanup_ready.set(false);
    spawn(async move {
        let result =
            crate::services::cloudflare::create_transfer_request(&attempt.request, &attempt.device)
                .await;
        if state.request_state.get_untracked() != RequestState::SendingRequest(request.request_id)
            || network_generation != crate::services::discovery::network_generation()
            || !matches!(
                state.network_status.get_untracked(),
                crate::app::NetworkServiceStatus::Running
            )
        {
            let _ = crate::services::cloudflare::cancel_transfer_request(request.request_id).await;
            state.clear_outgoing_p2p_signaling(request.request_id);
            state
                .p2p_cleanup_ready
                .set(!crate::services::cloudflare::has_pending_transfer_cleanup());
            return;
        }
        match result {
            Ok(()) => state.request_command.set(Some(attempt)),
            Err(error) => {
                let _ =
                    crate::services::cloudflare::cancel_transfer_request(request.request_id).await;
                state.clear_outgoing_p2p_signaling(request.request_id);
                state
                    .p2p_cleanup_ready
                    .set(!crate::services::cloudflare::has_pending_transfer_cleanup());
                log::warn!("Internet P2P signaling failed: {error}");
                state.request_state.set(RequestState::Failed(
                    request.request_id,
                    RequestError::Unreachable,
                ));
                state.request_visible.set(true);
                state
                    .send_notice
                    .set(Some(t!("send.p2p_signaling_failed").to_string()));
            }
        }
    });
}
