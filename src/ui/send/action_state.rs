//! Identify the action that owns the current outgoing request.
use crate::{app::AppState, domain::request::RequestState};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SendAction {
    Local,
    P2p,
}

pub(super) fn waiting_action(state: AppState) -> Option<SendAction> {
    let status = state.request_state.get();
    state.request_attempt.with(|attempt| {
        let attempt = attempt.as_ref()?;
        action_for_request(&status, attempt.request.request_id, attempt.require_quic)
    })
}

fn action_for_request(
    status: &RequestState,
    attempt_id: Uuid,
    require_quic: bool,
) -> Option<SendAction> {
    let id = match status {
        RequestState::SendingRequest(id)
        | RequestState::WaitingForPin(id)
        | RequestState::WaitingForRecipient(id) => *id,
        _ => return None,
    };
    (id == attempt_id).then_some(if require_quic {
        SendAction::P2p
    } else {
        SendAction::Local
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_matching_action_waits() {
        let id = Uuid::new_v4();
        for status in [
            RequestState::SendingRequest(id),
            RequestState::WaitingForPin(id),
            RequestState::WaitingForRecipient(id),
        ] {
            assert_eq!(
                action_for_request(&status, id, false),
                Some(SendAction::Local)
            );
            assert_eq!(action_for_request(&status, id, true), Some(SendAction::P2p));
            assert_eq!(action_for_request(&status, Uuid::new_v4(), true), None);
        }
        assert_eq!(
            action_for_request(&RequestState::Cancelled(id), id, true),
            None
        );
    }
}
