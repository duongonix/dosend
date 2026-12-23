use crate::{
    app::{AppState, DialogKind, ManualConnectRequest, ManualConnectStatus},
    fixtures,
};
use nsh_base::button;
use nsh_core::{element::input, prelude::*};
use rust_i18n::t;

use super::{
    components::icon_button,
    icons::{Icon, icon},
    theme,
};

mod app_info;
mod device_details;
mod friends;
pub(crate) mod qr;
mod settings_dialogs;

type DialogDetails = (String, String, AnyElement, String, Box<dyn Fn()>, bool);

pub fn dialog_layer(state: AppState) -> impl IntoElement {
    let action_owner = Owner::current();
    dynamic(move || {
        let Some(kind) = state.dialog.get() else {
            return view().hidden().into_element();
        };
        let panel = dialog_panel(state, kind, action_owner);
        if matches!(kind, DialogKind::DeviceDetails(_, _)) {
            nsh_base::dialog()
                .key("device-details")
                .label(t!("devices.device_details").to_string())
                .on_cancel(move || state.dialog.set(None))
                .child(panel)
                .into_element()
        } else {
            panel
        }
    })
    .into_element()
}

fn dialog_panel(state: AppState, kind: DialogKind, action_owner: Owner) -> AnyElement {
    if kind == DialogKind::Send {
        return super::send::desktop_layer(state);
    }
    let (title, description, body, primary_label, primary_action, primary_enabled): DialogDetails =
        match kind {
            DialogKind::Send => unreachable!("Send Files uses its dedicated flow layer"),
            DialogKind::Receive => (
                t!("incoming.title").to_string(),
                t!("request.receive_ready").to_string(),
                receive_body(),
                t!("common.close").to_string(),
                Box::new(move || state.dialog.set(None)),
                true,
            ),
            DialogKind::AppInfo => (
                t!("dialogs.app_info_title").to_string(),
                t!("dialogs.app_info_description").to_string(),
                app_info::body(),
                t!("common.close").to_string(),
                Box::new(move || state.dialog.set(None)),
                true,
            ),
            DialogKind::AppUpdate => (
                t!("updates.title").to_string(),
                t!("updates.description").to_string(),
                super::updates::body(state),
                t!("updates.update").to_string(),
                Box::new(move || crate::services::updates::start(state)),
                true,
            ),
            DialogKind::Qr => (
                t!("qr.my_code").to_string(),
                t!("dialogs.qr_description").to_string(),
                qr::body(state),
                t!("common.close").to_string(),
                Box::new(move || state.dialog.set(None)),
                true,
            ),
            DialogKind::QrScanner => (
                t!("dialogs.qr_scanner_title").to_string(),
                t!("dialogs.qr_scanner_description").to_string(),
                qr::scanner_body(),
                t!("common.close").to_string(),
                Box::new(move || qr::close_scanner(state)),
                true,
            ),
            DialogKind::AddFriend => (
                t!("devices.add_friend").to_string(),
                t!("devices.add_friend_hint").to_string(),
                friends::add_body(state),
                t!("devices.friend_request_send").to_string(),
                Box::new(move || state.request_internet_friend()),
                true,
            ),
            DialogKind::AboutAdvertisement => (
                t!("home.advertisement.preview_title").to_string(),
                t!("home.advertisement.preview_description").to_string(),
                demo_note(t!("home.advertisement.preview_notice").to_string()).into_element(),
                t!("common.done").to_string(),
                Box::new(move || state.dialog.set(None)),
                true,
            ),
            DialogKind::CancelTransfer(id) => (
                t!("dialogs.cancel_transfer_title").to_string(),
                t!("dialogs.cancel_transfer_description").to_string(),
                cancel_body(id),
                t!("transfer.cancel").to_string(),
                Box::new(move || {
                    state.cancelled_transfers.update(|items| {
                        if !items.contains(&id) {
                            items.push(id);
                        }
                    });
                    state.dialog.set(None);
                }),
                true,
            ),
            DialogKind::ClearHistory => (
                t!("dialogs.clear_history_title").to_string(),
                t!("dialogs.clear_history_description").to_string(),
                text(t!("dialogs.clear_history_confirm").to_string())
                    .text_size(px(12.0))
                    .text_color(theme::color(theme::SECONDARY))
                    .into_element(),
                t!("history.clear").to_string(),
                Box::new(move || {
                    state.clear_history();
                    state.dialog.set(None);
                }),
                true,
            ),
            DialogKind::ManualConnect => (
                t!("devices.manual_connect").to_string(),
                t!("dialogs.connect_description").to_string(),
                manual_connect_body(state),
                t!("common.connect").to_string(),
                Box::new(move || submit_manual_connect(state)),
                true,
            ),
            DialogKind::DeviceDetails(id, fingerprint) => (
                t!("devices.device_details").to_string(),
                t!("devices.device_details_hint").to_string(),
                device_details::body(state, id, fingerprint, action_owner),
                t!("common.close").to_string(),
                Box::new(move || state.dialog.set(None)),
                true,
            ),
            DialogKind::RenameLocalDevice => (
                t!("settings.local_device_name").to_string(),
                t!("dialogs.device_name_description").to_string(),
                local_name_body(state),
                t!("common.save").to_string(),
                Box::new(move || {
                    let name = state.local_device_name_draft.get_untracked();
                    if state.set_local_device_name(name) {
                        state.dialog.set(None);
                    }
                }),
                true,
            ),
            kind @ (DialogKind::NetworkLifecycle
            | DialogKind::PinSetup
            | DialogKind::PinChange
            | DialogKind::PinDisable
            | DialogKind::QuickSaveConfirmation(_)
            | DialogKind::PinVerification) => settings_dialogs::details(state, kind)
                .expect("settings dialog details exist for this dialog kind"),
        };
    let primary_danger = matches!(
        kind,
        DialogKind::CancelTransfer(_) | DialogKind::NetworkLifecycle
    );
    let width = if cfg!(any(target_os = "android", target_os = "ios")) {
        336.0
    } else {
        480.0
    };
    view()
        .test_id("app-dialog-layer")
        .absolute()
        .inset_0()
        .z_index(40)
        .flex_row()
        .items_center()
        .justify_center()
        .p(px(18.0))
        .bg(rgb(0x000000).opacity(0.82))
        .on_file_drag_enter(move |_: &nsh_core::element::FileDragEvent| {
            state.send_drop_active.set(true)
        })
        .on_file_drag_leave(move || state.send_drop_active.set(false))
        .on_file_drop(move |event: &nsh_core::element::FileDropEvent| {
            super::send::handle_drop(state, &event.uris)
        })
        .child(
            view()
                .w(px(width))
                .max_w(relative(1.0))
                .p(px(22.0))
                .gap_4()
                .rounded(px(28.0))
                .bg(theme::color(theme::SURFACE_ELEVATED))
                .child(
                    view()
                        .flex_row()
                        .items_start()
                        .justify_between()
                        .gap_3()
                        .child(
                            view()
                                .flex_1()
                                .gap_1()
                                .child(
                                    text(title)
                                        .text_size(px(19.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme::color(theme::TEXT)),
                                )
                                .child(
                                    text(description)
                                        .text_size(px(12.0))
                                        .text_color(theme::color(theme::SECONDARY)),
                                ),
                        )
                        .child(icon_button(
                            Icon::Close,
                            t!("common.close_dialog").to_string(),
                            move || {
                                if kind == DialogKind::AppUpdate
                                    && matches!(
                                        state.update.get_untracked(),
                                        crate::services::updates::UpdateState::Installing(_)
                                    )
                                {
                                    return;
                                } else if kind == DialogKind::PinVerification {
                                    state.cancel_sender_pin();
                                } else if kind == DialogKind::QrScanner {
                                    qr::close_scanner(state);
                                } else {
                                    state.dialog.set(None);
                                }
                            },
                        )),
                )
                .child(body)
                .child(if kind == DialogKind::AppUpdate {
                    super::updates::actions(state)
                } else if kind == DialogKind::AppInfo {
                    app_info::actions()
                } else if kind == DialogKind::QrScanner {
                    qr::scanner_actions(state)
                } else if kind == DialogKind::Qr {
                    qr::display_actions(state)
                } else {
                    view()
                        .w_full()
                        .flex_row()
                        .justify_end()
                        .items_center()
                        .gap_2()
                        .child(when(
                            move || {
                                !matches!(
                                    kind,
                                    DialogKind::DeviceDetails(_, _)
                                        | DialogKind::AppInfo
                                        | DialogKind::AddFriend
                                )
                            },
                            move || {
                                secondary_button(
                                    t!("common.cancel").to_string(),
                                    settings_dialogs::cancel_action(state, kind).unwrap_or_else(
                                        || Box::new(move || state.dialog.set(None)),
                                    ),
                                )
                            },
                        ))
                        .child(primary_button(
                            primary_label,
                            primary_enabled,
                            primary_danger,
                            primary_action,
                        ))
                        .into_element()
                }),
        )
        .into_element()
}

fn receive_body() -> AnyElement {
    text(t!("request.receive_hint").to_string())
        .text_size(px(12.0))
        .text_color(theme::color(theme::SECONDARY))
        .into_element()
}

fn cancel_body(id: u8) -> AnyElement {
    let filename = fixtures::TRANSFERS
        .iter()
        .find(|transfer| transfer.id == id)
        .map(|transfer| transfer.filename.to_owned())
        .unwrap_or_else(|| t!("dialogs.transfer_fallback").to_string());
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .p(px(13.0))
        .rounded(px(18.0))
        .bg(theme::color(theme::SURFACE))
        .child(icon(Icon::Close, 18.0, theme::WARNING))
        .child(
            text(filename)
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::color(theme::TEXT)),
        )
        .into_element()
}

fn manual_connect_body(state: AppState) -> AnyElement {
    view()
        .gap_3()
        .child(
            input()
                .h(px(42.0))
                .px(px(12.0))
                .rounded(px(20.0))
                .bg(theme::color(theme::SURFACE))
                .placeholder(t!("dialogs.address_placeholder").to_string())
                .placeholder_color(rgb(theme::SECONDARY))
                .text_color(theme::color(theme::TEXT))
                .default_value(state.manual_address.get())
                .on_change(move |value: &str| state.manual_address.set(value.to_owned())),
        )
        .child(
            input()
                .h(px(42.0))
                .px(px(12.0))
                .rounded(px(20.0))
                .bg(theme::color(theme::SURFACE))
                .placeholder(t!("dialogs.port_placeholder").to_string())
                .placeholder_color(rgb(theme::SECONDARY))
                .text_color(theme::color(theme::TEXT))
                .default_value(state.manual_port.get())
                .on_change(move |value: &str| state.manual_port.set(value.to_owned())),
        )
        .child(dynamic(move || match state.manual_connect_status.get() {
            ManualConnectStatus::Connecting => text(t!("discovery.connecting").to_string())
                .text_size(px(11.0))
                .text_color(theme::color(theme::SECONDARY))
                .into_element(),
            _ => view().hidden().into_element(),
        }))
        .into_element()
}

fn local_name_body(state: AppState) -> AnyElement {
    view()
        .gap_2()
        .child(
            input()
                .h(px(42.0))
                .px(px(12.0))
                .rounded(px(20.0))
                .bg(theme::color(theme::SURFACE))
                .default_value(state.local_device_name_draft.get())
                .text_color(theme::color(theme::TEXT))
                .on_change(move |value: &str| state.local_device_name_draft.set(value.to_owned())),
        )
        .into_element()
}

fn submit_manual_connect(state: AppState) {
    let address = state.manual_address.get();
    let port = match state.manual_port.get().parse::<u16>() {
        Ok(port) if port > 0 => port,
        _ => {
            state
                .manual_connect_status
                .set(ManualConnectStatus::Failed("invalid_port".to_owned()));
            return;
        }
    };
    let generation = state
        .manual_connect_generation
        .get_untracked()
        .saturating_add(1);
    state.manual_connect_generation.set(generation);
    state
        .manual_connect_status
        .set(ManualConnectStatus::Connecting);
    state.manual_connect_request.set(Some(ManualConnectRequest {
        generation,
        address,
        port,
    }));
}

fn manual_error_message(code: &str) -> String {
    match code {
        "invalid_address" => t!("discovery.invalid_ip").to_string(),
        "invalid_port" => t!("discovery.invalid_port").to_string(),
        "timeout" => t!("discovery.timeout").to_string(),
        "incompatible" => t!("device.status.incompatible").to_string(),
        "identity_conflict" => t!("discovery.identity_conflict").to_string(),
        "queue_full" => t!("discovery.busy").to_string(),
        "invalid_response" => t!("discovery.invalid_response").to_string(),
        _ => t!("discovery.unreachable").to_string(),
    }
}

fn demo_note(message: impl Into<String>) -> impl IntoElement {
    let message = message.into();
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .p(px(10.0))
        .rounded(px(9.0))
        .bg(theme::color(theme::SURFACE_HOVER))
        .child(icon(Icon::Shield, 14.0, theme::PRIMARY_LIGHT))
        .child(
            text(message)
                .text_size(px(10.0))
                .text_color(theme::color(theme::SECONDARY)),
        )
}

pub(super) fn primary_button(
    label: impl Into<String>,
    enabled: bool,
    danger: bool,
    action: impl Fn() + 'static,
) -> impl IntoElement {
    let label = label.into();
    let color = if !enabled {
        0x252525
    } else if danger {
        theme::ERROR
    } else {
        theme::LIME
    };
    let fg = if !enabled {
        0x666666
    } else if danger {
        0xFFFFFF
    } else {
        theme::DARK
    };
    button()
        .flex_shrink_0()
        .px(px(15.0))
        .py(px(10.0))
        .rounded_full()
        .bg(theme::color(color))
        .hover(move |style| {
            style.bg(theme::color(if enabled {
                theme::accent_hover(color)
            } else {
                color
            }))
        })
        .active(|s| s.opacity(0.75))
        .accessibility_label(label.clone())
        .disabled(!enabled)
        .on_press(action)
        .child(
            text(label)
                .text_size(px(13.0))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::color(fg)),
        )
}

pub(super) fn secondary_button(
    label: impl Into<String>,
    action: impl Fn() + 'static,
) -> impl IntoElement {
    let label = label.into();
    button()
        .flex_shrink_0()
        .px(px(15.0))
        .py(px(10.0))
        .rounded_full()
        .bg(theme::color(theme::ERROR))
        .hover(|s| s.bg(theme::color(theme::TRANSFER_ACTION_DANGER_HOVER)))
        .active(|s| s.opacity(0.75))
        .accessibility_label(label.clone())
        .on_press(action)
        .child(
            text(label)
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::color(0xFFFFFF)),
        )
}
