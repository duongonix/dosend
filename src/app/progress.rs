use crate::app::AppState;
use nsh_core::prelude::*;
use uuid::Uuid;

/// Applies transfer snapshots and releases nominated ICE state once a transfer is done.
pub fn apply_progress(
    state: AppState,
    session_id: Uuid,
    next: crate::domain::transfer::Progress,
) -> bool {
    let mut accepted = false;
    let mut terminal = None;
    state.approved_transfer.update(|session| {
        if let Some(session) = session
            && session.request.request_id == session_id
        {
            let status = next.status;
            accepted = session.progress.apply(&session.request, next);
            if accepted && status.is_terminal() {
                terminal = Some((
                    session.request.clone(),
                    session.receiving,
                    session.progress.clone(),
                    session.save_history,
                    session.auto_finish,
                ));
            }
        }
    });
    if let Some((request, receiving, progress, save_history, auto_finish)) = terminal {
        if matches!(
            progress.status,
            crate::domain::transfer::Status::Completed | crate::domain::transfer::Status::Cancelled
        ) {
            crate::services::discovery::quic::clear_ice(request.request_id);
        }
        let peer = if receiving {
            request.sender_name.clone()
        } else {
            outgoing_peer_name(state, &request)
        };
        let direction = if receiving {
            crate::domain::TransferDirection::Receiving
        } else {
            crate::domain::TransferDirection::Sending
        };
        let timestamp_ms = crate::services::requests::now_ms().min(i64::MAX as u64) as i64;
        if save_history {
            let entries = crate::services::history::records_for_transfer(
                &request,
                peer,
                direction,
                &progress,
                timestamp_ms,
            );
            let mut history = state.history.get_untracked();
            crate::services::history::upsert(&mut history, entries);
            crate::services::history::save(&history);
            state.history.set(history);
        }
        if receiving && auto_finish && progress.status == crate::domain::transfer::Status::Completed
        {
            schedule_auto_finish(state, request.request_id);
        }
    }
    accepted
}

fn schedule_auto_finish(state: AppState, request_id: Uuid) {
    spawn(async move {
        timer(std::time::Duration::from_secs(2)).await;
        let still_visible = state.page.get_untracked() == crate::app::Page::Transfers
            && state.approved_transfer.with_untracked(|session| {
                session.as_ref().is_some_and(|session| {
                    session.request.request_id == request_id
                        && session.receiving
                        && session.progress.status == crate::domain::transfer::Status::Completed
                })
            });
        if still_visible {
            state.approved_transfer.set(None);
            state.transfer_details_open.set(false);
            state.send_flow.set(None);
            state.page.set(crate::app::Page::Home);
        }
    });
}

fn outgoing_peer_name(
    state: AppState,
    request: &crate::domain::request::TransferRequest,
) -> String {
    state
        .request_attempt
        .with_untracked(|attempt| {
            attempt
                .as_ref()
                .filter(|attempt| attempt.request.request_id == request.request_id)
                .map(|attempt| attempt.device.name.clone())
        })
        .or_else(|| {
            state.discovery.with_untracked(|snapshot| {
                snapshot
                    .devices
                    .iter()
                    .find(|device| device.id == request.recipient_id)
                    .map(|device| device.name.clone())
            })
        })
        .unwrap_or_else(|| request.recipient_id.to_string())
}
