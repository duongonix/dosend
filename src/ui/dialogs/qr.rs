//! Device QR display and explicit image import.
use nsh_base::button;
use nsh_core::prelude::*;
use rust_i18n::t;

use super::{
    super::{
        icons::{Icon, icon},
        theme,
    },
    manual_error_message,
};
use crate::{
    app::{AppState, DeviceListTab, DialogKind, ManualConnectStatus, Page},
    domain::send::SelectedItem,
    services::{
        discovery::qr,
        file_picker::{self, Selection},
    },
};

pub(super) fn body(state: AppState) -> AnyElement {
    dynamic(move || {
        let name = state.local_device_name.get();
        match qr::own_payload(&name) {
            Ok(value) => view()
                .items_center()
                .gap_3()
                .child(text(name).text_color(theme::color(theme::TEXT)))
                .child(qr_canvas(&value))
                .into_element(),
            Err(_) => text(t!("dialogs.qr_unavailable").to_string())
                .text_color(theme::color(theme::SECONDARY))
                .into_element(),
        }
    })
    .into_element()
}

pub(super) fn display_actions(state: AppState) -> AnyElement {
    let owner = Owner::current();
    let saving = signal(false);
    dynamic(move || {
        view()
            .w_full()
            .flex_row()
            .justify_end()
            .items_center()
            .gap_2()
            .child(super::secondary_button(
                t!("common.cancel").to_string(),
                move || {
                    state.dialog.set(None);
                },
            ))
            .child(super::primary_button(
                t!("common.save").to_string(),
                !saving.get(),
                false,
                move || {
                    if saving.get_untracked() {
                        return;
                    }
                    let value = match qr::own_payload(&state.local_device_name.get_untracked()) {
                        Ok(value) => value,
                        Err(_) => {
                            state.qr_notice_toast.set(Some("qr_save_failed".into()));
                            return;
                        }
                    };
                    saving.set(true);
                    owner.run(|| {
                        spawn(async move {
                            let result = qr::save_png(value).await;
                            saving.set(false);
                            match result {
                                Ok(true) => state.qr_notice_toast.set(Some("qr_saved".into())),
                                Ok(false) => {}
                                Err(error) => state.qr_notice_toast.set(Some(error.into())),
                            }
                        });
                    });
                },
            ))
            .into_element()
    })
    .into_element()
}

fn qr_canvas(value: &str) -> AnyElement {
    let Some(matrix) = qr::matrix(value) else {
        return view().hidden().into_element();
    };
    let side = 260.0_f32;
    let module = (side / (matrix.len() as f32 + 8.0)).floor().max(1.0);
    let offset = (side - module * matrix.len() as f32) / 2.0;
    let mut painter = Painter::new()
        .fill_color(rgb(0xffffff))
        .fill_rect(0.0, 0.0, side, side);
    for (y, row) in matrix.iter().enumerate() {
        for (x, dark) in row.iter().enumerate() {
            if *dark {
                painter = painter.fill_color(rgb(0x000000)).fill_rect(
                    offset + x as f32 * module,
                    offset + y as f32 * module,
                    module,
                    module,
                );
            }
        }
    }
    canvas(painter).size(px(side)).into_element()
}

pub(super) fn scanner_body() -> AnyElement {
    text(t!("qr.import_hint").to_string())
        .text_color(theme::color(theme::SECONDARY))
        .into_element()
}

pub(super) fn scanner_actions(state: AppState) -> AnyElement {
    let owner = Owner::current();
    dynamic(move || {
        view()
            .w_full()
            .flex_row()
            .justify_end()
            .gap_2()
            .child(
                button()
                    .flex_shrink_0()
                    .px(px(16.0))
                    .py(px(14.0))
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .rounded_full()
                    .bg(theme::color(theme::LIME))
                    .hover(|style| style.bg(theme::color(theme::accent_hover(theme::LIME))))
                    .disabled(matches!(
                        state.manual_connect_status.get(),
                        ManualConnectStatus::Connecting
                    ))
                    .on_press(move || owner.run(|| import_image(state)))
                    .child(icon(Icon::Image, 18.0, theme::DARK))
                    .child(
                        text(t!("dialogs.qr_choose_image").to_string())
                            .text_color(theme::color(theme::DARK)),
                    ),
            )
            .into_element()
    })
    .into_element()
}

fn import_image(state: AppState) {
    if matches!(
        state.manual_connect_status.get_untracked(),
        ManualConnectStatus::Connecting
    ) {
        return;
    }
    state
        .manual_connect_status
        .set(ManualConnectStatus::Connecting);
    let generation = state
        .manual_connect_generation
        .get_untracked()
        .saturating_add(1);
    state.manual_connect_generation.set(generation);
    spawn(async move {
        let picked = file_picker::pick_qr_image().await;
        if !current(state, generation) {
            return;
        }
        let item = match picked {
            Ok(None) => {
                state.manual_connect_status.set(ManualConnectStatus::Idle);
                return;
            }
            Ok(Some(Selection::Paths(mut paths))) if paths.len() == 1 => {
                SelectedItem::pending_path(paths.remove(0), false)
            }
            Ok(Some(Selection::Documents(mut items))) if items.len() == 1 => items.remove(0),
            _ => {
                state.manual_connect_status.set(ManualConnectStatus::Idle);
                state.qr_notice_toast.set(Some("image_unavailable".into()));
                return;
            }
        };
        let result = nsh_core::element::blocking(move || qr::decode_image(&item))
            .await
            .unwrap_or(Err("invalid_image"));
        if !current(state, generation) {
            return;
        }
        state.manual_connect_status.set(ManualConnectStatus::Idle);
        match result {
            Ok(card) => {
                let conflict = state.discovery.with_untracked(|snapshot| {
                    snapshot.devices.iter().any(|device| {
                        device.id == card.uid
                            && card
                                .device()
                                .is_ok_and(|c| c.fingerprint != device.fingerprint)
                    })
                });
                if conflict {
                    state.qr_notice_toast.set(Some("identity_conflict".into()));
                    return;
                }
                match qr::save_connected(card) {
                    Ok(cards) => {
                        let devices: Vec<_> =
                            cards.iter().filter_map(|card| card.device().ok()).collect();
                        let nearby = state.discovery.get_untracked().devices;
                        let devices = devices
                            .into_iter()
                            .map(|device| {
                                nearby
                                    .iter()
                                    .find(|peer| {
                                        peer.id == device.id
                                            && peer.fingerprint == device.fingerprint
                                    })
                                    .cloned()
                                    .unwrap_or(device)
                            })
                            .collect();
                        state.connected_devices.set(devices);
                        state.dialog.set(None);
                        state.device_list_tab.set(DeviceListTab::Connected);
                        state.page.set(Page::Devices);
                        state.qr_notice_toast.set(Some("connected".into()));
                    }
                    Err(error) => state.qr_notice_toast.set(Some(error.into())),
                }
            }
            Err(error) => state.qr_notice_toast.set(Some(error.into())),
        }
    });
}

fn current(state: AppState, generation: u64) -> bool {
    state.dialog.get_untracked() == Some(DialogKind::QrScanner)
        && state.manual_connect_generation.get_untracked() == generation
}

pub(super) fn close_scanner(state: AppState) {
    state
        .manual_connect_generation
        .update(|value| *value = value.saturating_add(1));
    state.manual_connect_status.set(ManualConnectStatus::Idle);
    state.dialog.set(None);
}

pub(crate) fn qr_error_message(code: &str) -> String {
    match code {
        "image_unavailable" => t!("dialogs.qr_image_unavailable").to_string(),
        "image_too_large" => t!("dialogs.qr_image_too_large").to_string(),
        "invalid_image" => t!("dialogs.qr_invalid_image").to_string(),
        "qr_not_found" => t!("dialogs.qr_not_found").to_string(),
        "qr_ambiguous" => t!("dialogs.qr_ambiguous").to_string(),
        "qr_storage_failed" => t!("qr.storage_failed").to_string(),
        "qr_save_failed" => t!("qr.save_failed").to_string(),
        _ => manual_error_message(code),
    }
}
