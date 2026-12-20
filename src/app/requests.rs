//! UI-thread adapter for the metadata control channel. Worker threads only return typed events.
pub use crate::services::requests::Attempt;
use crate::{
    app::AppState,
    domain::request::*,
    services::requests::{self, Inbox, IncomingRequest},
};
use nsh_core::prelude::*;
use rust_i18n::t;
use uuid::Uuid;

mod outgoing;
mod p2p;
#[path = "progress.rs"]
mod progress;
mod signaled;
pub use p2p::submit_p2p;
pub use progress::apply_progress;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApprovedTransfer {
    pub request: TransferRequest,
    pub receiving: bool,
    pub progress: crate::domain::transfer::Progress,
    pub save_history: bool,
    pub auto_finish: bool,
}

pub fn install(state: AppState) -> Inbox {
    let (inbox, events) = Inbox::new();
    install_inbox(state, inbox, events)
}

/// Attach an existing inbox; the explicit Windows verification example uses a real local TLS peer.
pub fn install_inbox(
    state: AppState,
    inbox: Inbox,
    events: flume::Receiver<IncomingRequest>,
) -> Inbox {
    let owner = Owner::current();
    let progress_events = inbox.progress_events();
    let progress_owner = Owner::current();
    let auto_accept_inbox = inbox.clone();
    let cancellation_inbox = inbox.clone();
    let incoming_inbox = inbox.clone();
    spawn(async move {
        while let Ok(event) = progress_events.recv_async().await {
            progress_owner.run(|| apply_progress(state, event.session_id, event.progress));
        }
    });
    spawn(async move {
        while let Ok(incoming) = events.recv_async().await {
            let id = incoming.request.request_id;
            if state.consume_remote_transfer_cancellation(id) {
                let _ = cancellation_inbox.decide(id, Decision::Cancelled);
                continue;
            }
            if incoming.request.expires_at_unix_ms <= requests::now_ms() {
                continue;
            }
            if incoming.preview_replaced {
                signaled::reconcile_preview(state, &incoming);
                continue;
            }
            if !incoming_inbox.is_pending_locally(&incoming.request) {
                continue;
            }
            let mut destination_error = false;
            if state.should_auto_accept(&incoming) {
                let inbox = auto_accept_inbox.clone();
                let decision = blocking(move || inbox.decide(id, Decision::Accepted))
                    .await
                    .unwrap_or(Err(RequestError::StorageUnavailable));
                match decision {
                    Ok(request) => {
                        notify_remote_decision(state, id, true);
                        enter_transfer(state, request, true);
                        continue;
                    }
                    Err(RequestError::StorageUnavailable | RequestError::UnsupportedStorage) => {
                        destination_error = true;
                    }
                    Err(_) => {}
                }
            }
            state.incoming_requests.update(|queue| {
                if queue.len() < 128 && !queue.iter().any(|entry| entry.request.request_id == id) {
                    queue.push(incoming.clone());
                }
            });
            if destination_error {
                state.incoming_visible.set(Some(id));
                state
                    .incoming_error
                    .set(Some("folder_not_available".to_owned()));
            } else if state.incoming_visible.get_untracked().is_none() {
                state.incoming_visible.set(Some(id));
                state.incoming_error.set(None);
            }
            // Never hold up in-app delivery while the OS permission prompt is open.
            owner.run(|| spawn(notify(state, incoming.clone())));
            let expires = incoming.request.expires_at_unix_ms;
            owner.run(|| {
                spawn(async move {
                    timer(std::time::Duration::from_millis(
                        expires.saturating_sub(requests::now_ms()),
                    ))
                    .await;
                    if state.incoming_response_busy.get_untracked() == Some(id) {
                        return;
                    }
                    dismiss_incoming(state, id);
                })
            });
        }
    });
    spawn(async move {
        loop {
            let pressed = nsh_core::element::next_notification_press().await;
            if let Ok(id) = Uuid::parse_str(&pressed)
                && state.incoming_requests.with_untracked(|queue| {
                    queue.iter().any(|r| {
                        r.request.request_id == id
                            && r.request.expires_at_unix_ms > requests::now_ms()
                    })
                })
            {
                state.incoming_visible.set(Some(id));
            }
        }
    });
    outgoing::install(state, owner, inbox.clone());
    signaled::install(state, owner, inbox.clone());
    let receiver_inbox = inbox.clone();
    let response_owner = Owner::current();
    effect(move || {
        if let Some((id, decision)) = state.response_command.get() {
            state.response_command.set(None);
            if decision == Decision::Accepted
                && state.incoming_response_busy.get_untracked() == Some(id)
            {
                return;
            }
            if decision == Decision::Accepted && !state.can_accept_request() {
                state
                    .incoming_error
                    .set(Some("request.accept_unavailable".to_owned()));
                return;
            }
            if decision == Decision::Rejected {
                let _ = receiver_inbox.decide(id, Decision::Rejected);
                notify_remote_decision(state, id, false);
                dismiss_incoming(state, id);
                return;
            }
            if decision == Decision::Cancelled {
                if receiver_inbox.decide(id, Decision::Cancelled).is_ok() {
                    state.clear_remote_transfer_cancellation(id);
                }
                dismiss_incoming(state, id);
                return;
            }
            state.incoming_response_busy.set(Some(id));
            let inbox = receiver_inbox.clone();
            response_owner.run(|| {
                spawn(async move {
                    let result = blocking(move || inbox.decide(id, decision))
                        .await
                        .unwrap_or(Err(RequestError::StorageUnavailable));
                    response_owner.run(|| {
                        if state.incoming_response_busy.get_untracked() == Some(id) {
                            state.incoming_response_busy.set(None);
                        }
                        match result {
                            Ok(request) => {
                                state.incoming_error.set(None);
                                if decision == Decision::Accepted {
                                    notify_remote_decision(state, id, true);
                                    enter_transfer(state, request, true);
                                } else {
                                    notify_remote_decision(state, id, false);
                                }
                                dismiss_incoming(state, id);
                            }
                            Err(
                                RequestError::StorageUnavailable | RequestError::UnsupportedStorage,
                            ) if decision == Decision::Accepted => {
                                state
                                    .incoming_error
                                    .set(Some("folder_not_available".to_owned()));
                            }
                            Err(error) if decision == Decision::Accepted => {
                                state
                                    .incoming_error
                                    .set(Some(acceptance_error_key(error).to_owned()));
                            }
                            Err(_) => dismiss_incoming(state, id),
                        }
                    });
                })
            });
        }
    });
    let expiry_inbox = inbox.clone();
    spawn(async move {
        loop {
            timer(std::time::Duration::from_millis(500)).await;
            for incoming in state.incoming_requests.get_untracked() {
                if state.incoming_response_busy.get_untracked() == Some(incoming.request.request_id)
                {
                    continue;
                }
                if !expiry_inbox.is_pending_locally(&incoming.request) {
                    dismiss_incoming(state, incoming.request.request_id);
                }
            }
        }
    });
    inbox
}

fn notify_remote_decision(state: AppState, request_id: Uuid, accepted: bool) {
    if !state.is_remote_signaling_request(request_id) {
        state.remember_remote_decision(request_id, accepted);
        return;
    }
    state.clear_remote_signaling_request(request_id);
    spawn(async move {
        if let Err(error) =
            crate::services::cloudflare::decide_transfer_request(request_id, accepted).await
        {
            log::warn!("Internet transfer decision signal failed: {error}");
        }
    });
}

async fn notify(state: AppState, incoming: IncomingRequest) {
    use nsh_core::{
        element::*,
        notifications::{Notification, NotificationPermission},
    };
    if !state.notifications.get_untracked() {
        return;
    }
    let permission = match notification_permission().await {
        NotificationPermission::Default => request_notification_permission().await,
        other => other,
    };
    if !matches!(permission, NotificationPermission::Granted)
        || incoming.request.expires_at_unix_ms <= requests::now_ms()
        || !state.incoming_requests.with_untracked(|queue| {
            queue
                .iter()
                .any(|entry| entry.request.request_id == incoming.request.request_id)
        })
    {
        return;
    }
    let locale = state.language.get_untracked().code();
    let title = t!("request.incoming_title", locale = locale).to_string();
    let body = t!(
        "request.notification",
        locale = locale,
        device = incoming.request.sender_name,
        count = incoming.request.item_count
    )
    .to_string();
    let _ = show_notification(Notification::new(
        incoming.request.request_id.to_string(),
        title,
        body,
    ))
    .await;
}

pub fn select_recipient(state: AppState, id: Uuid) {
    if state
        .request_state
        .with_untracked(RequestState::blocks_submission)
    {
        return;
    }
    let available = state
        .discovery
        .with_untracked(|snapshot| snapshot.device_is_available(id))
        || state.internet_friends.with_untracked(|friends| {
            friends.iter().any(|device| {
                device.id == id
                    && device.available
                    && device.connection_candidates.iter().any(|candidate| {
                        candidate.method == crate::domain::ConnectivityMethod::Internet
                    })
            })
        });
    if !available {
        return;
    }
    state
        .send_draft
        .update(|draft| draft.selected_device = Some(id));
}

pub fn respond_incoming(state: AppState, id: Uuid, decision: Decision) {
    if state.incoming_response_busy.get_untracked() == Some(id) {
        return;
    }
    if state
        .incoming_requests
        .with_untracked(|queue| queue.iter().any(|entry| entry.request.request_id == id))
    {
        state.response_command.set(Some((id, decision)));
    }
}

fn acceptance_error_key(error: RequestError) -> &'static str {
    match error {
        RequestError::Busy => "request.accept_retry",
        RequestError::Expired => "request.accept_expired",
        RequestError::Cancelled => "request.accept_cancelled",
        _ => "request.accept_failed",
    }
}

pub fn enter_transfer(state: AppState, request: TransferRequest, receiving: bool) {
    let settings = state.settings.get_untracked();
    enter_transfer_with_policy(
        state,
        request,
        receiving,
        if receiving {
            settings.receive.save_history
        } else {
            settings.send.save_history
        },
        receiving && settings.receive.auto_finish,
    );
}

pub fn enter_transfer_with_policy(
    state: AppState,
    request: TransferRequest,
    receiving: bool,
    save_history: bool,
    auto_finish: bool,
) {
    if !receiving {
        state.clear_outgoing_p2p_signaling(request.request_id);
        crate::services::cloudflare::forget_pending_transfer_request(request.request_id);
        state
            .p2p_cleanup_ready
            .set(!crate::services::cloudflare::has_pending_transfer_cleanup());
    }
    if state.approved_transfer.with_untracked(|s| {
        s.as_ref()
            .is_some_and(|s| s.request.request_id == request.request_id)
    }) {
        return;
    }
    // Approval ends the request lifecycle for both sides. The approved transfer itself
    // remains the lock until it reaches a terminal progress state.
    state.request_state.set(RequestState::Idle);
    if receiving {
        state.request_attempt.set(None);
    }
    state.approved_transfer.set(Some(ApprovedTransfer {
        progress: crate::domain::transfer::Progress::queued(&request),
        request,
        receiving,
        save_history,
        auto_finish,
    }));
    state.transfer_details_open.set(true);
    state.request_visible.set(false);
    state.dialog.set(None);
    state.page.set(crate::app::Page::Transfers);
    state.transfer_filter.set(if receiving {
        crate::app::TransferFilter::Receiving
    } else {
        crate::app::TransferFilter::Sending
    });
    state
        .send_flow
        .set(if cfg!(any(target_os = "android", target_os = "ios")) {
            Some(crate::domain::send::SendFlowStep::Transferring)
        } else {
            None
        });
}

/// Only explicit user actions call this; reactive metadata/discovery updates never do.
pub fn submit(state: AppState) {
    if state
        .request_state
        .with_untracked(RequestState::blocks_submission)
    {
        return;
    }
    if !state.can_send() {
        state
            .send_notice
            .set(Some(t!("send.select_items_and_device").to_string()));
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
    let Some(device) = discovery.devices.into_iter().find(|device| {
        Some(device.id) == draft.selected_device && device.id != sender_id && device.available
    }) else {
        return;
    };
    let now = requests::now_ms();
    let request = match TransferRequest::from_draft(
        &draft,
        sender_id,
        discovery.local.name,
        discovery.local.platform,
        now,
    ) {
        Ok(request) => request,
        Err(_) => {
            state
                .send_notice
                .set(Some(t!("request.invalid_metadata").to_string()));
            return;
        }
    };
    let mut attempt = Attempt {
        request,
        device,
        sources: draft.items.clone(),
        save_history: state.settings.get_untracked().send.save_history,
        require_quic: false,
    };
    // Retry an unchanged failed logical request with the same ID, while its TTL remains valid.
    if let Some(previous) = state.request_attempt.get_untracked()
        && previous.request.recipient_id == attempt.request.recipient_id
        && previous.request.sender_id == attempt.request.sender_id
        && previous.request.items == attempt.request.items
        && previous.request.expires_at_unix_ms > now
    {
        if matches!(
            state.request_state.get_untracked(),
            RequestState::Cancelled(_)
        ) {
            return;
        }
        attempt.request = previous.request;
    }
    state
        .request_state
        .set(RequestState::SendingRequest(attempt.request.request_id));
    state.request_attempt.set(Some(attempt.clone()));
    state.request_visible.set(false);
    state.send_notice.set(None);
    state.request_command.set(Some(attempt));
}

pub fn cancel_local(state: AppState) {
    let status = state.request_state.get_untracked();
    if matches!(status, RequestState::WaitingForPin(_))
        || state.pin_sender_challenge.get_untracked().is_some()
    {
        if let Some(attempt) = state.request_attempt.get_untracked() {
            state.cancel_outgoing_p2p_signaling(attempt.request.request_id);
        }
        state.cancel_sender_pin();
        return;
    }
    if state.request_state.with_untracked(|status| {
        matches!(
            status,
            RequestState::SendingRequest(_) | RequestState::WaitingForRecipient(_)
        )
    }) && let Some(attempt) = state.request_attempt.get_untracked()
    {
        state.cancel_outgoing_p2p_signaling(attempt.request.request_id);
        state
            .request_state
            .set(RequestState::Cancelled(attempt.request.request_id));
        state.cancel_request_command.set(Some(attempt));
    }
    state.request_visible.set(false);
}

pub fn dismiss_incoming(state: AppState, id: Uuid) {
    state.clear_remote_signaling_request(id);
    state
        .incoming_requests
        .update(|queue| queue.retain(|entry| entry.request.request_id != id));
    if state.incoming_visible.get_untracked() == Some(id) {
        state.incoming_error.set(None);
        state.incoming_visible.set(
            state
                .incoming_requests
                .with_untracked(|queue| queue.first().map(|entry| entry.request.request_id)),
        );
    }
    nsh_core::element::close_notification(id.to_string());
}
