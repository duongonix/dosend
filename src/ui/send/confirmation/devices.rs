use nsh_base::button;
use nsh_core::prelude::*;
use rust_i18n::t;

use crate::{
    app::{AppState, DeviceListTab},
    domain::{Device, DeviceKind},
    services::discovery::DiscoveryStatus,
    ui::{
        icons::{Icon, icon},
        theme::{self, color, send_confirmation as tokens},
    },
};

pub fn list_height(state: AppState) -> f32 {
    let tab = state.device_list_tab.get();
    let count = crate::ui::components::devices_for_tab(state, tab).len();
    let row_height = if count == 0 {
        72.0
    } else {
        count as f32 * tokens::DEVICE_HEIGHT + count.saturating_sub(1) as f32 * tokens::DEVICE_GAP
    };
    44.0 + row_height
}

pub fn section(state: AppState) -> impl IntoElement {
    view()
        .flex_col()
        .flex_shrink_0()
        .child(
            view()
                .h(px(20.0))
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(t!("send.choose_device").to_string())
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(tokens::TEXT)),
                )
                .child(when(
                    move || state.discovery.with(|snapshot| snapshot.preview),
                    || {
                        text(t!("common.preview_data").to_string())
                            .text_size(px(10.0))
                            .text_color(color(tokens::MUTED))
                    },
                )),
        )
        .child(dynamic(move || {
            let snapshot = state.discovery.get();
            let tab = state.device_list_tab.get();
            let devices = crate::ui::components::devices_for_tab(state, tab);
            let content = match (&snapshot.status, devices.is_empty(), tab) {
                (DiscoveryStatus::Failed(_), _, DeviceListTab::Recent) => {
                    status("send.discovery_error", "send.discovery_retry_hint")
                }
                (DiscoveryStatus::Searching, true, DeviceListTab::Recent) => {
                    status("send.searching_devices", "send.same_network")
                }
                (_, true, DeviceListTab::Recent) => status("send.no_devices", "send.same_network"),
                (_, true, DeviceListTab::Connected) => {
                    status("devices.no_qr_connected", "devices.no_connected_hint")
                }
                (_, true, DeviceListTab::Favorites) => {
                    status("devices.no_favorites", "devices.no_favorites_hint")
                }
                (_, true, DeviceListTab::Friends) => {
                    status("devices.no_friends", "devices.no_friends_hint")
                }
                _ => {
                    let group = view()
                        .flex_col()
                        .gap(px(tokens::DEVICE_GAP))
                        .children(devices.into_iter().map(|device| device_row(state, device)));
                    group.into_element()
                }
            };
            view()
                .mt(px(8.0))
                .flex_col()
                .gap(px(8.0))
                .child(crate::ui::components::device_filter_tabs(state))
                .child(content)
        }))
        .child(when(
            move || {
                state
                    .send_draft
                    .with(|draft| draft.selected_device.is_some())
                    && !state.recipient_available()
                    && !state.p2p_recipient_available()
            },
            || {
                text(t!("send.device_disconnected").to_string())
                    .mt(px(6.0))
                    .text_size(px(11.0))
                    .text_color(color(crate::ui::theme::WARNING))
            },
        ))
}

fn status(title: &'static str, hint: &'static str) -> AnyElement {
    view()
        .min_h(px(72.0))
        .justify_center()
        .gap(px(4.0))
        .child(
            text(t!(title).to_string())
                .text_size(px(12.0))
                .text_color(color(tokens::SECONDARY)),
        )
        .child(
            text(t!(hint).to_string())
                .text_size(px(11.0))
                .text_color(color(tokens::MUTED)),
        )
        .into_element()
}

fn device_row(state: AppState, device: Device) -> impl IntoElement {
    let connection_tags =
        crate::ui::components::connection_method_tags(&device.connection_candidates);
    let selected = computed(move || {
        state
            .send_draft
            .with(|draft| draft.selected_device == Some(device.id))
    });
    button()
        .test_id(&format!("send-device-{}", device.id))
        .disabled(move || {
            !crate::ui::components::device_is_selectable(state, device.id, device.fingerprint)
                || state
                    .request_state
                    .with(crate::domain::request::RequestState::blocks_submission)
        })
        .accessibility_label(t!("devices.send_to", device = device.name).to_string())
        .on_press(move || {
            if crate::ui::components::device_is_selectable(state, device.id, device.fingerprint) {
                crate::app::requests::select_recipient(state, device.id);
            }
        })
        .py(px(14.0))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .px(px(10.0))
        .rounded(px(22.0))
        .bg(move || {
            color(if selected.get() {
                tokens::SELECTED
            } else {
                tokens::GROUP
            })
        })
        .hover(move |style| {
            style.bg(move || {
                color(if selected.get() {
                    tokens::SELECTED_HOVER
                } else {
                    tokens::HOVER
                })
            })
        })
        .focus_visible(|style| style.opacity(0.88))
        .child(device_icon(device.kind))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(2.0))
                .child(
                    text(device.name)
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || {
                            color(if selected.get() {
                                theme::DARK
                            } else {
                                tokens::TEXT
                            })
                        }),
                )
                .child(connection_tags),
        )
}

fn device_icon(kind: DeviceKind) -> impl IntoElement {
    let (glyph, accent) = match kind {
        DeviceKind::Phone => (Icon::Phone, theme::PINK),
        DeviceKind::Tablet => (Icon::Tablet, theme::LAVENDER),
        DeviceKind::Unknown => (Icon::Info, theme::WHITE),
        DeviceKind::Desktop => (Icon::Monitor, theme::ORANGE),
        DeviceKind::Laptop => (Icon::Laptop, theme::ORANGE),
    };
    view()
        .size(px(34.0))
        .flex_shrink_0()
        .rounded(px(14.0))
        .items_center()
        .justify_center()
        .bg(color(tokens::HOVER))
        .child(icon(glyph, 23.0, accent))
}
