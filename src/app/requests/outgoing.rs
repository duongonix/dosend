//! App-owned outgoing workers survive confirmation dialog changes.
use super::{AppState, Attempt, enter_transfer_with_policy};
use crate::{domain::request::*, services::requests};
use nsh_core::prelude::*;
use rust_i18n::t;
use std::time::Duration;

pub(super) fn install(state: AppState, owner: Owner, inbox: requests::Inbox) {
    let restore_state = state;
    spawn(async move {
        let recovered = blocking(crate::services::transfer::outgoing_sessions::load)
            .await
            .unwrap_or_default();
        restore_state.recovery_sessions.set(recovered);
    });
    let transfer_inbox = inbox.clone();
    effect(move || {
        if let Some(attempt) = state.request_command.get() {
            state.request_command.set(None);
            owner.run(|| spawn(send(state, attempt, transfer_inbox.clone(), None)));
        }
    });
    let pin_inbox = inbox.clone();
    effect(move || {
        if let Some((attempt, challenge, pin)) = state.pin_sender_command.get() {
            state.pin_sender_command.set(None);
            owner.run(|| {
                spawn(send(
                    state,
                    attempt,
                    pin_inbox.clone(),
                    Some((challenge, pin)),
                ))
            });
        }
    });
    effect(move || {
        if let Some(attempt) = state.cancel_request_command.get() {
            state.cancel_request_command.set(None);
            owner.run(|| {
                spawn(async move {
                    // Retry once if cancellation raced initial request insertion.
                    for _ in 0..2 {
                        let attempt = attempt.clone();
                        if blocking(move || {
                            requests::client::decision(&attempt.device, &attempt.request, true)
                        })
                        .await
                        .is_ok_and(|r| r.is_ok())
                        {
                            break;
                        }
                        timer(Duration::from_millis(300)).await;
                    }
                })
            });
        }
    });
    let resume_inbox = inbox.clone();
    effect(move || {
        if let Some(attempt) = state.resume_session_command.get() {
            state.resume_session_command.set(None);
            owner.run(|| spawn(resume(state, attempt, resume_inbox.clone())));
        }
    });
    effect(move || {
        if let Some(id) = state.discard_session_command.get() {
            state.discard_session_command.set(None);
            owner.run(|| {
                spawn(async move {
                    let _ =
                        blocking(move || crate::services::transfer::outgoing_sessions::remove(id))
                            .await;
                })
            });
        }
    });
}

async fn send(
    state: AppState,
    attempt: Attempt,
    inbox: requests::Inbox,
    pin: Option<(crate::services::security::PinChallenge, String)>,
) {
    let id = attempt.request.request_id;
    if state.is_outgoing_p2p_signaling(id) {
        send_p2p(state, attempt, inbox, pin).await;
        return;
    }
    let worker = attempt.clone();
    let result = blocking(move || {
        let pin = pin
            .as_ref()
            .map(|(challenge, value)| (challenge, value.as_str()));
        requests::client::send_with_pin(&worker.device, &worker.request, pin)
    })
    .await
    .unwrap_or(Err(requests::client::SendError::Request(
        RequestError::Unreachable,
    )));
    if state.request_state.get_untracked() != RequestState::SendingRequest(id) {
        // Closing/resetting the flow can race the first POST. Cancel after it settles too.
        let worker = attempt.clone();
        let _ = blocking(move || requests::client::decision(&worker.device, &worker.request, true))
            .await;
        return;
    }
    match result {
        Ok(_) => {
            state.finish_sender_pin_submission();
        }
        Err(requests::client::SendError::PinRequired(challenge)) => {
            state.show_sender_pin_challenge(*challenge);
            return;
        }
        Err(requests::client::SendError::Request(RequestError::PinIncorrect)) => {
            state.request_state.set(RequestState::WaitingForPin(id));
            state.pin_sender_busy.set(false);
            state.pin_sender_error.set(Some("pin_wrong".to_owned()));
            return;
        }
        Err(requests::client::SendError::Request(RequestError::PinRateLimited)) => {
            state.request_state.set(RequestState::WaitingForPin(id));
            state.pin_sender_busy.set(false);
            state
                .pin_sender_error
                .set(Some("pin_rate_limited".to_owned()));
            return;
        }
        Err(requests::client::SendError::Request(error)) => {
            fail(state, id, error);
            state.pin_sender_busy.set(false);
            return;
        }
    }
    state
        .request_state
        .set(RequestState::WaitingForRecipient(id));
    loop {
        if state.request_state.get_untracked() != RequestState::WaitingForRecipient(id) {
            return;
        }
        if requests::now_ms() >= attempt.request.expires_at_unix_ms {
            state.cancel_outgoing_p2p_signaling(id);
            crate::services::cloudflare::forget_pending_transfer_request(id);
            state
                .p2p_cleanup_ready
                .set(!crate::services::cloudflare::has_pending_transfer_cleanup());
            state.request_state.set(RequestState::Expired(id));
            state
                .send_notice
                .set(Some(t!("request.expired_detail").to_string()));
            return;
        }
        let worker = attempt.clone();
        let result =
            blocking(move || requests::client::decision(&worker.device, &worker.request, false))
                .await
                .unwrap_or(Err(RequestError::Unreachable));
        if state.request_state.get_untracked() != RequestState::WaitingForRecipient(id) {
            return;
        }
        match result {
            Ok(Decision::Accepted) => {
                start_transfer(state, attempt, inbox).await;
                return;
            }
            Ok(Decision::Rejected | Decision::Cancelled) => {
                state.clear_outgoing_p2p_signaling(id);
                crate::services::cloudflare::forget_pending_transfer_request(id);
                state
                    .p2p_cleanup_ready
                    .set(!crate::services::cloudflare::has_pending_transfer_cleanup());
                state.request_state.set(RequestState::Idle);
                state.request_attempt.set(None);
                state
                    .send_notice
                    .set(Some(t!("request.rejected").to_string()));
                return;
            }
            Ok(Decision::Pending) => {}
            Err(RequestError::Timeout | RequestError::Unreachable | RequestError::Busy) => {
                // A temporary outage must not authorize a second send or imply receiver approval.
            }
            Err(error) => {
                fail(state, id, error);
                return;
            }
        }
        timer(Duration::from_millis(750)).await;
    }
}

struct P2pDirectStop(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl P2pDirectStop {
    fn stop(&self) {
        self.0.store(true, std::sync::atomic::Ordering::Release);
    }
}

impl Drop for P2pDirectStop {
    fn drop(&mut self) {
        self.stop();
    }
}

enum P2pDirectEvent {
    Registered,
    Accepted,
    Rejected,
    PinRequired(Box<crate::services::security::PinChallenge>),
    PinIncorrect,
    PinRateLimited,
    Unavailable,
    Failed(RequestError),
}

async fn send_p2p(
    state: AppState,
    attempt: Attempt,
    inbox: requests::Inbox,
    pin: Option<(crate::services::security::PinChallenge, String)>,
) {
    let id = attempt.request.request_id;
    let (events_tx, events_rx) = std::sync::mpsc::channel();
    let stopped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let worker_stopped = stopped.clone();
    let direct_attempt = attempt.clone();
    spawn(async move {
        let first_attempt = direct_attempt.clone();
        let result = blocking(move || {
            let pin = pin
                .as_ref()
                .map(|(challenge, value)| (challenge, value.as_str()));
            requests::client::send_with_pin(&first_attempt.device, &first_attempt.request, pin)
        })
        .await
        .unwrap_or(Err(requests::client::SendError::Request(
            RequestError::Unreachable,
        )));
        if worker_stopped.load(std::sync::atomic::Ordering::Acquire) {
            return;
        }
        match result {
            Ok(_) => {
                if events_tx.send(P2pDirectEvent::Registered).is_err() {
                    return;
                }
                while !worker_stopped.load(std::sync::atomic::Ordering::Acquire)
                    && requests::now_ms() < direct_attempt.request.expires_at_unix_ms
                {
                    timer(Duration::from_secs(3)).await;
                    if worker_stopped.load(std::sync::atomic::Ordering::Acquire) {
                        return;
                    }
                    let worker = direct_attempt.clone();
                    let decision = blocking(move || {
                        requests::client::decision(&worker.device, &worker.request, false)
                    })
                    .await
                    .unwrap_or(Err(RequestError::Unreachable));
                    if worker_stopped.load(std::sync::atomic::Ordering::Acquire) {
                        return;
                    }
                    match decision {
                        Ok(Decision::Accepted) => {
                            let _ = events_tx.send(P2pDirectEvent::Accepted);
                            return;
                        }
                        Ok(Decision::Rejected | Decision::Cancelled) => {
                            let _ = events_tx.send(P2pDirectEvent::Rejected);
                            return;
                        }
                        Ok(Decision::Pending)
                        | Err(
                            RequestError::Timeout
                            | RequestError::Unreachable
                            | RequestError::Busy
                            | RequestError::ConnectionLost,
                        ) => {}
                        Err(error) => {
                            let _ = events_tx.send(P2pDirectEvent::Failed(error));
                            return;
                        }
                    }
                }
            }
            Err(requests::client::SendError::PinRequired(challenge)) => {
                let _ = events_tx.send(P2pDirectEvent::PinRequired(challenge));
            }
            Err(requests::client::SendError::Request(RequestError::PinIncorrect)) => {
                let _ = events_tx.send(P2pDirectEvent::PinIncorrect);
            }
            Err(requests::client::SendError::Request(RequestError::PinRateLimited)) => {
                let _ = events_tx.send(P2pDirectEvent::PinRateLimited);
            }
            Err(requests::client::SendError::Request(
                RequestError::Timeout
                | RequestError::Unreachable
                | RequestError::Busy
                | RequestError::ConnectionLost
                | RequestError::Expired,
            )) => {
                let _ = events_tx.send(P2pDirectEvent::Unavailable);
            }
            Err(requests::client::SendError::Request(error)) => {
                let _ = events_tx.send(P2pDirectEvent::Failed(error));
            }
        }
    });
    let _stop_direct_worker = P2pDirectStop(stopped);
    log::info!("Internet P2P sender is waiting for an authenticated receiver decision");

    state
        .request_state
        .set(RequestState::WaitingForRecipient(id));
    let mut direct_registered = false;
    loop {
        if state.request_state.get_untracked() != RequestState::WaitingForRecipient(id) {
            return;
        }
        if let Some(accepted) = state.remote_transfer_decision(id, false) {
            log::info!("Sender consumed Internet P2P decision; accepted={accepted}");
            if accepted {
                state.remote_transfer_decision(id, true);
                _stop_direct_worker.stop();
                log::info!("Internet P2P request accepted; starting the transfer engine");
                start_transfer(state, attempt, inbox).await;
            } else {
                reject_remote_request(state, id);
            }
            return;
        }
        loop {
            match events_rx.try_recv() {
                Ok(P2pDirectEvent::Registered) => {
                    direct_registered = true;
                    state.finish_sender_pin_submission();
                }
                Ok(P2pDirectEvent::Accepted) => {
                    log::info!("Direct request path accepted Internet P2P request");
                    _stop_direct_worker.stop();
                    start_transfer(state, attempt, inbox).await;
                    return;
                }
                Ok(P2pDirectEvent::Rejected) => {
                    reject_remote_request(state, id);
                    return;
                }
                Ok(P2pDirectEvent::PinRequired(challenge)) => {
                    state.show_sender_pin_challenge(*challenge);
                    return;
                }
                Ok(P2pDirectEvent::PinIncorrect) => {
                    state.request_state.set(RequestState::WaitingForPin(id));
                    state.pin_sender_busy.set(false);
                    state.pin_sender_error.set(Some("pin_wrong".to_owned()));
                    return;
                }
                Ok(P2pDirectEvent::PinRateLimited) => {
                    state.request_state.set(RequestState::WaitingForPin(id));
                    state.pin_sender_busy.set(false);
                    state
                        .pin_sender_error
                        .set(Some("pin_rate_limited".to_owned()));
                    return;
                }
                Ok(P2pDirectEvent::Unavailable) => break,
                Ok(P2pDirectEvent::Failed(error)) => {
                    fail(state, id, error);
                    state.pin_sender_busy.set(false);
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Empty)
                | Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
            }
        }
        if state.request_state.get_untracked() != RequestState::WaitingForRecipient(id) {
            return;
        }
        if requests::now_ms() >= attempt.request.expires_at_unix_ms {
            log::warn!("Internet P2P request expired while waiting for a receiver decision");
            state.cancel_outgoing_p2p_signaling(id);
            crate::services::cloudflare::forget_pending_transfer_request(id);
            state
                .p2p_cleanup_ready
                .set(!crate::services::cloudflare::has_pending_transfer_cleanup());
            state.request_state.set(RequestState::Expired(id));
            state
                .send_notice
                .set(Some(t!("request.expired_detail").to_string()));
            return;
        }
        if !direct_registered {
            timer(Duration::from_millis(250)).await;
        } else {
            timer(Duration::from_millis(750)).await;
        }
    }
}

async fn start_transfer(state: AppState, attempt: requests::Attempt, inbox: requests::Inbox) {
    let id = attempt.request.request_id;
    state.request_state.set(RequestState::Accepted(id));
    enter_transfer_with_policy(
        state,
        attempt.request.clone(),
        false,
        attempt.save_history,
        false,
    );
    let worker = attempt.clone();
    let engine_inbox = inbox.clone();
    let (result, persisted) = blocking(move || {
        if crate::services::transfer::outgoing_sessions::save(&worker).is_err() {
            return (Err(RequestError::StorageUnavailable), false);
        }
        let result = crate::services::transfer::sender::send_files_with_preference(
            &worker.device,
            &worker.request,
            &worker.sources,
            &engine_inbox,
            worker.transfer_preference(),
        );
        if result.is_ok() || result == Err(RequestError::Cancelled) {
            crate::services::transfer::outgoing_sessions::remove(worker.request.request_id);
        }
        (result, true)
    })
    .await
    .unwrap_or((Err(RequestError::Unreachable), false));
    if let Err(error) = result {
        log::warn!("Outgoing file transfer failed: error={error:?}");
        if persisted && error != RequestError::Cancelled {
            state.recovery_sessions.update(|sessions| {
                if !sessions
                    .iter()
                    .any(|saved| saved.request.request_id == attempt.request.request_id)
                {
                    sessions.push(attempt.clone());
                }
            });
        }
        if !persisted {
            fail_transfer(state, &inbox, &attempt.request, error);
        }
        state.send_notice.set(Some(
            t!(crate::ui::request_notice::error_key(error)).to_string(),
        ));
    }
}

fn reject_remote_request(state: AppState, id: uuid::Uuid) {
    state.remote_transfer_decision(id, true);
    state.clear_outgoing_p2p_signaling(id);
    crate::services::cloudflare::forget_pending_transfer_request(id);
    state
        .p2p_cleanup_ready
        .set(!crate::services::cloudflare::has_pending_transfer_cleanup());
    state.request_state.set(RequestState::Idle);
    state.request_attempt.set(None);
    state
        .send_notice
        .set(Some(t!("request.rejected").to_string()));
}

async fn resume(state: AppState, mut attempt: requests::Attempt, inbox: requests::Inbox) {
    if let Some(device) = state.discovery.with_untracked(|snapshot| {
        snapshot
            .devices
            .iter()
            .find(|device| {
                device.id == attempt.device.id && device.fingerprint == attempt.device.fingerprint
            })
            .cloned()
    }) {
        attempt.device = device;
    }
    enter_transfer_with_policy(
        state,
        attempt.request.clone(),
        false,
        attempt.save_history,
        false,
    );
    let worker = attempt.clone();
    let engine_inbox = inbox.clone();
    let (result, engine_started) = blocking(move || {
        let result = crate::services::transfer::sender::send_files_with_preference(
            &worker.device,
            &worker.request,
            &worker.sources,
            &engine_inbox,
            worker.transfer_preference(),
        );
        if result.is_ok() || result == Err(RequestError::Cancelled) {
            crate::services::transfer::outgoing_sessions::remove(worker.request.request_id);
        }
        (result, true)
    })
    .await
    .unwrap_or((Err(RequestError::Unreachable), false));
    state.recovery_sessions.update(|sessions| {
        if result.is_ok() || result == Err(RequestError::Cancelled) {
            sessions.retain(|saved| saved.request.request_id != attempt.request.request_id);
        } else if !sessions
            .iter()
            .any(|saved| saved.request.request_id == attempt.request.request_id)
        {
            sessions.push(attempt.clone());
        }
    });
    if let Err(error) = result
        && !engine_started
    {
        fail_transfer(state, &inbox, &attempt.request, error);
    }
}

fn fail_transfer(
    state: AppState,
    inbox: &requests::Inbox,
    request: &TransferRequest,
    error: RequestError,
) {
    use crate::domain::transfer::{Progress, Status};
    let mut progress = state
        .approved_transfer
        .with_untracked(|session| {
            session
                .as_ref()
                .filter(|session| session.request.request_id == request.request_id)
                .map(|session| session.progress.clone())
        })
        .unwrap_or_else(|| Progress::queued(request));
    progress.status = match error {
        RequestError::Cancelled => Status::Cancelled,
        RequestError::ConnectionLost => Status::ConnectionLost,
        _ => Status::Failed,
    };
    for file in progress.files.values_mut() {
        if file.status != Status::Completed {
            file.status = progress.status;
            file.speed = 0;
        }
    }
    progress.sequence = progress.sequence.saturating_add(1);
    inbox.publish_progress(request.request_id, progress);
}

fn fail(state: AppState, id: uuid::Uuid, error: RequestError) {
    log::warn!("Outgoing request failed before transfer: error={error:?}");
    state.cancel_outgoing_p2p_signaling(id);
    state.request_state.set(RequestState::Failed(id, error));
    state.request_visible.set(true);
}
