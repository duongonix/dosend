use nsh_base::button;
use nsh_core::prelude::*;
use rust_i18n::t;

use crate::{
    app::{AppState, NetworkServiceStatus},
    ui::{
        icons::{Icon, icon},
        theme,
    },
};

pub fn action(state: AppState) -> AnyElement {
    // Keep the submission task alive when request-state updates rebuild this button's dynamic UI.
    let action_owner = Owner::current();
    dynamic(move || {
        let label = if super::action_state::waiting_action(state)
            == Some(super::action_state::SendAction::P2p)
        {
            t!("request.waiting_button").to_string()
        } else {
            t!("send.p2p").to_string()
        };
        let reason = disabled_reason(state);
        button()
            .test_id("send-p2p-submit")
            .flex_shrink_0()
            .px(px(12.0))
            .py(px(10.0))
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(7.0))
            .rounded_full()
            .bg(theme::color(if reason.is_none() {
                theme::BLUE
            } else {
                theme::SURFACE_HOVER
            }))
            .hover(|style| {
                style.bg(theme::color(if reason.is_none() {
                    theme::accent_hover(theme::BLUE)
                } else {
                    theme::SURFACE_ELEVATED
                }))
            })
            .accessibility_label(match reason {
                Some(reason) => format!("{label}. {}", t!(reason)),
                None => label.clone(),
            })
            .disabled(move || disabled_reason(state).is_some())
            .on_press(move || {
                action_owner.run(|| crate::app::requests::submit_p2p(state));
            })
            .child(icon(
                Icon::Send,
                15.0,
                if reason.is_none() {
                    theme::WHITE
                } else {
                    theme::BLUE
                },
            ))
            .child(
                text(label)
                    .number_of_lines(1)
                    .text_size(px(12.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::color(if reason.is_none() {
                        theme::WHITE
                    } else {
                        theme::SECONDARY
                    })),
            )
            .into_element()
    })
    .into_element()
}

pub fn status_hint(state: AppState) -> AnyElement {
    dynamic(move || match disabled_reason(state) {
        _ if super::action_state::waiting_action(state).is_some() => view().hidden().into_element(),
        Some(reason) => text(t!(reason).to_string())
            .number_of_lines(1)
            .text_size(px(10.0))
            .text_color(theme::color(theme::SECONDARY))
            .into_element(),
        None => view().hidden().into_element(),
    })
    .into_element()
}

#[derive(Clone, Copy)]
struct Readiness {
    has_items: bool,
    has_target: bool,
    receiver_available: bool,
    network_enabled: bool,
    network_running: bool,
    signaling_ready: bool,
    presence_ready: bool,
    cleanup_ready: bool,
    busy: bool,
}

fn disabled_reason(state: AppState) -> Option<&'static str> {
    match state.request_state.get() {
        crate::domain::request::RequestState::SendingRequest(id)
            if state.is_outgoing_p2p_signaling(id) =>
        {
            return Some("send.p2p_sending_request");
        }
        crate::domain::request::RequestState::WaitingForRecipient(id)
            if state.is_outgoing_p2p_signaling(id) =>
        {
            return Some("send.p2p_waiting_receiver");
        }
        crate::domain::request::RequestState::WaitingForPin(id)
            if state.is_outgoing_p2p_signaling(id) =>
        {
            return Some("send.p2p_waiting_pin");
        }
        _ => {}
    }
    let draft = state.send_draft.get();
    let local = state.local_p2p_device().is_some();
    let readiness = Readiness {
        has_items: draft.is_sendable(true),
        has_target: draft.selected_device.is_some(),
        receiver_available: state.p2p_recipient_available(),
        network_enabled: state.settings.with(|settings| settings.network_enabled),
        network_running: matches!(state.network_status.get(), NetworkServiceStatus::Running),
        signaling_ready: local
            || matches!(
                state.cloudflare_status.get(),
                crate::services::cloudflare::CloudflareRuntimeStatus::Registered(_)
            ),
        presence_ready: local || state.cloudflare_presence_online.get(),
        cleanup_ready: local || state.p2p_cleanup_ready.get(),
        busy: state.send_busy.get()
            || state.picker_open.get()
            || state
                .request_state
                .with(crate::domain::request::RequestState::blocks_submission)
            || state.approved_transfer.with(|transfer| transfer.is_some()),
    };
    unavailable_reason(readiness)
}

fn unavailable_reason(readiness: Readiness) -> Option<&'static str> {
    if !readiness.has_items || !readiness.has_target {
        return Some("send.p2p_select_items_device");
    }
    if !readiness.receiver_available {
        return Some("send.p2p_receiver_unavailable");
    }
    if !readiness.network_enabled || !readiness.network_running {
        return Some("send.p2p_server_disabled");
    }
    if !readiness.signaling_ready {
        return Some("send.p2p_signaling_unavailable");
    }
    if !readiness.presence_ready {
        return Some("send.p2p_presence_unavailable");
    }
    if readiness.busy {
        return Some("send.p2p_busy");
    }
    if !readiness.cleanup_ready {
        return Some("send.p2p_cleanup_pending");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{Readiness, unavailable_reason};

    fn ready_for_signaling() -> Readiness {
        Readiness {
            has_items: true,
            has_target: true,
            receiver_available: true,
            network_enabled: true,
            network_running: true,
            signaling_ready: true,
            presence_ready: true,
            cleanup_ready: true,
            busy: false,
        }
    }

    #[test]
    fn reports_missing_selection_before_network_status() {
        let mut readiness = ready_for_signaling();
        readiness.has_items = false;
        assert_eq!(
            unavailable_reason(readiness),
            Some("send.p2p_select_items_device")
        );
    }

    #[test]
    fn reports_server_disabled_when_network_service_is_not_running() {
        let mut readiness = ready_for_signaling();
        readiness.network_running = false;
        assert_eq!(
            unavailable_reason(readiness),
            Some("send.p2p_server_disabled")
        );
    }

    #[test]
    fn waits_for_local_internet_presence_before_enabling() {
        let mut readiness = ready_for_signaling();
        readiness.presence_ready = false;
        assert_eq!(
            unavailable_reason(readiness),
            Some("send.p2p_presence_unavailable")
        );
    }

    #[test]
    fn enables_when_the_friend_route_and_transfer_engine_are_ready() {
        assert_eq!(unavailable_reason(ready_for_signaling()), None);
    }

    #[test]
    fn p2p_action_and_status_are_localized() {
        assert_eq!(t!("send.p2p", locale = "en").to_string(), "Send P2P");
        assert_eq!(t!("send.p2p", locale = "vi").to_string(), "Gửi P2P");
        assert_eq!(t!("send.p2p", locale = "en").to_string(), "Send P2P");
    }
}
