use super::*;

pub(super) fn details(state: AppState, kind: DialogKind) -> Option<DialogDetails> {
    match kind {
        DialogKind::NetworkLifecycle => {
            let action = state.pending_network_action.get_untracked();
            let primary = match action {
                Some(crate::app::NetworkAction::Restart) => t!("settings.confirm_restart"),
                Some(crate::app::NetworkAction::Stop) => t!("settings.confirm_stop"),
                _ => t!("common.confirm"),
            }
            .to_string();
            Some((
                t!("settings.active_transfer_title").to_string(),
                t!("settings.active_transfer_description").to_string(),
                text(t!("settings.active_transfer_warning").to_string())
                    .text_size(px(12.0))
                    .text_color(theme::color(theme::SECONDARY))
                    .into_element(),
                primary,
                Box::new(move || state.apply_pending_network_action(true)),
                true,
            ))
        }
        DialogKind::QuickSaveConfirmation(favorites_only) => Some((
            if favorites_only {
                t!("settings.quick_save_favorites").to_string()
            } else {
                t!("settings.quick_save").to_string()
            },
            if favorites_only {
                t!("settings.quick_save_favorites_confirm").to_string()
            } else {
                t!("settings.quick_save_confirm").to_string()
            },
            text(t!("settings.quick_save_security_note").to_string())
                .text_size(px(12.0))
                .text_color(theme::color(theme::SECONDARY))
                .into_element(),
            t!("settings.enable").to_string(),
            Box::new(move || state.enable_quick_save_after_confirmation(favorites_only)),
            true,
        )),
        DialogKind::PinSetup | DialogKind::PinChange | DialogKind::PinDisable => {
            let (title, description, label) = match kind {
                DialogKind::PinSetup => (
                    t!("settings.pin_setup_title").to_string(),
                    t!("settings.pin_setup_description").to_string(),
                    t!("common.save").to_string(),
                ),
                DialogKind::PinChange => (
                    t!("settings.pin_change_title").to_string(),
                    t!("settings.pin_change_description").to_string(),
                    t!("common.save").to_string(),
                ),
                _ => (
                    t!("settings.pin_disable_title").to_string(),
                    t!("settings.pin_disable_description").to_string(),
                    t!("settings.disable_pin").to_string(),
                ),
            };
            Some((
                title,
                description,
                pin_dialog_body(state, kind),
                label,
                Box::new(move || state.submit_pin_dialog()),
                true,
            ))
        }
        DialogKind::PinVerification => Some((
            t!("request.pin_required_title").to_string(),
            t!("request.pin_required_description").to_string(),
            sender_pin_body(state),
            t!("request.verify_pin").to_string(),
            Box::new(move || state.submit_sender_pin()),
            !state.pin_sender_busy.get(),
        )),
        _ => None,
    }
}

pub(super) fn cancel_action(state: AppState, kind: DialogKind) -> Option<Box<dyn Fn()>> {
    match kind {
        DialogKind::NetworkLifecycle => {
            Some(Box::new(move || state.apply_pending_network_action(false)))
        }
        DialogKind::PinSetup | DialogKind::PinChange | DialogKind::PinDisable => {
            Some(Box::new(move || {
                state.dialog.set(None);
                state.pin_current.set(String::new());
                state.pin_value.set(String::new());
                state.pin_confirm.set(String::new());
                state.pin_error.set(None);
            }))
        }
        DialogKind::PinVerification => Some(Box::new(move || state.cancel_sender_pin())),
        _ => None,
    }
}

fn pin_dialog_body(state: AppState, kind: DialogKind) -> AnyElement {
    let current = matches!(kind, DialogKind::PinChange | DialogKind::PinDisable);
    let next = !matches!(kind, DialogKind::PinDisable);
    let mut body = view().gap_2();
    if current {
        body = body.child(pin_input(
            t!("settings.pin_current").to_string(),
            state.pin_current,
        ));
    }
    if next {
        body = body
            .child(pin_input(
                t!("settings.pin_new").to_string(),
                state.pin_value,
            ))
            .child(pin_input(
                t!("settings.pin_confirm").to_string(),
                state.pin_confirm,
            ));
    }
    body.into_element()
}

fn pin_input(label: String, value: Signal<String>) -> AnyElement {
    input()
        .h(px(42.0))
        .px(px(12.0))
        .rounded(px(18.0))
        .bg(theme::color(theme::SURFACE))
        .placeholder(label.clone())
        .placeholder_color(rgb(theme::SECONDARY))
        .text_color(theme::color(theme::TEXT))
        .masked(true)
        .max_length(6)
        .value(move || value.get())
        .on_change(move |text: &str| {
            value.set(text.chars().filter(char::is_ascii_digit).take(6).collect())
        })
        .into_element()
}

fn sender_pin_body(state: AppState) -> AnyElement {
    let device = state
        .request_attempt
        .get_untracked()
        .map(|attempt| attempt.device.name)
        .unwrap_or_default();
    view()
        .gap_2()
        .child(
            text(device)
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::color(theme::TEXT)),
        )
        .child(pin_input(
            t!("request.pin_entry").to_string(),
            state.pin_sender_value,
        ))
        .into_element()
}
