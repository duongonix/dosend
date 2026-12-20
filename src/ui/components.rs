use crate::{
    app::{AppState, DialogKind},
    domain::{ConnectionCandidate, Device, DeviceKind},
};
use nsh_base::button;
use nsh_core::{element::ImageAsset, prelude::*};
use rust_i18n::t;

use super::{
    icons::{Icon, icon},
    theme,
};

const APP_ICON: ImageAsset = asset!("brand/dosend-icon.png");

pub fn brand(size: f32) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap(px(if size < 32.0 { 8.0 } else { 12.0 }))
        .child(
            image(APP_ICON)
                .size(px(if size < 32.0 { 22.0 } else { size }))
                .object_fit(ResizeMode::Contain),
        )
        .child(
            text("Dosend")
                .text_size(px(if size < 32.0 { 16.0 } else { 20.0 }))
                .font_weight(if size < 32.0 {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::SEMIBOLD
                })
                .text_color(theme::color(theme::TEXT)),
        )
}

pub fn centered_page(content: impl IntoElement) -> impl IntoElement {
    view()
        .w_full()
        .flex_col()
        .items_center()
        .child(view().w_full().max_w(px(700.0)).child(content))
}

pub fn centered_full_page(content: impl IntoElement) -> impl IntoElement {
    view()
        .w_full()
        .h_full()
        .flex_row()
        .justify_center()
        .child(view().w_full().h_full().max_w(px(700.0)).child(content))
}

pub fn icon_button(
    kind: Icon,
    label: impl Into<String>,
    action: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .p(px(13.5))
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(theme::color(theme::SURFACE_ELEVATED))
        .hover(|s| s.bg(theme::color(theme::SURFACE_HOVER)))
        .active(|s| s.opacity(0.72))
        .accessibility_label(label.into())
        .on_press(action)
        .child(icon(kind, 17.0, theme::TEXT))
}

pub fn network_status(label: impl Into<String>) -> impl IntoElement {
    let label = label.into();
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            view()
                .size(px(7.0))
                .rounded_full()
                .bg(theme::color(theme::SUCCESS)),
        )
        .child(
            text(label)
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::color(theme::SECONDARY)),
        )
}

pub fn discovery_network_status(state: AppState) -> AnyElement {
    dynamic(move || {
        let snapshot = state.discovery.get();
        let label = match snapshot.status {
            crate::services::discovery::DiscoveryStatus::Searching => {
                t!("send.searching_devices").to_string()
            }
            crate::services::discovery::DiscoveryStatus::Ready => {
                t!("device.status.online").to_string()
            }
            crate::services::discovery::DiscoveryStatus::Degraded(_)
            | crate::services::discovery::DiscoveryStatus::Failed(_) => {
                t!("send.discovery_error").to_string()
            }
        };
        network_status(label).into_element()
    })
    .into_element()
}

pub fn page_heading(title: impl Into<String>, description: impl Into<String>) -> impl IntoElement {
    let title = title.into();
    let description = description.into();
    view()
        .gap_1()
        .child(
            text(title)
                .text_size(px(26.0))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::color(theme::TEXT)),
        )
        .child(
            text(description)
                .text_size(px(13.0))
                .text_color(theme::color(theme::SECONDARY)),
        )
}

pub fn section_heading(title: impl Into<String>, count: Option<&'static str>) -> impl IntoElement {
    let title = title.into();
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            text(title)
                .text_size(px(16.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::color(theme::TEXT)),
        )
        .child(match count {
            Some(count) => text(count)
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::color(theme::MUTED))
                .into_element(),
            None => view().hidden().into_element(),
        })
}

pub fn quiet_link(label: impl Into<String>, action: impl Fn() + 'static) -> impl IntoElement {
    let label = label.into();
    button()
        .flex_row()
        .items_center()
        .gap_1()
        .px_2()
        .py_1()
        .rounded(px(8.0))
        .hover(|s| s.bg(theme::color(theme::SURFACE_HOVER)))
        .active(|s| s.opacity(0.72))
        .accessibility_label(label.clone())
        .on_press(action)
        .child(
            text(label)
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::color(theme::PRIMARY_LIGHT)),
        )
        .child(icon(Icon::ArrowRight, 14.0, theme::PRIMARY_LIGHT))
}

pub fn action_card(
    title: impl Into<String>,
    description: impl Into<String>,
    kind: Icon,
    accent: u32,
    action: impl Fn() + 'static,
) -> AnyElement {
    let title = title.into();
    let description = description.into();
    let foreground = theme::accent_foreground(accent);
    button()
        .relative()
        .flex_1()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .gap(px(16.0))
        .p(px(22.0))
        .rounded(px(28.0))
        .bg(theme::color(accent))
        .hover(|style| style.bg(theme::color(theme::accent_hover(accent))))
        .active(|style| style.bg(theme::color(theme::accent_pressed(accent))))
        .focus_visible(|style| style.opacity(0.9))
        .accessibility_label(title.clone())
        .on_press(action)
        .child(icon(kind, 40.0, foreground))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(6.0))
                .child(
                    text(title)
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                        .text_size(px(22.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::color(foreground)),
                )
                .child(
                    text(description)
                        .number_of_lines(2)
                        .text_size(px(13.0))
                        .text_color(theme::color(foreground)),
                ),
        )
        .into_element()
}

pub fn device_card(state: AppState, device: Device, mobile: bool) -> AnyElement {
    let connection_tags = connection_method_tags(&device.connection_candidates);
    button()
        .test_id(&format!("device-info-{}", device.id))
        .flex_shrink_0()
        .py(px(if mobile { 12.0 } else { 14.0 }))
        .flex_row()
        .items_center()
        .gap_3()
        .px(px(12.0))
        .rounded(px(24.0))
        .bg(theme::color(theme::SURFACE))
        .hover(|s| s.bg(theme::color(theme::SURFACE_HOVER)))
        .active(|s| s.opacity(0.9))
        .focus_visible(|s| s.border(px(2.0)).border_color(theme::color(theme::FOCUS)))
        .accessibility_label(device.name.clone())
        .on_press(move || {
            state.dialog.set(Some(DialogKind::DeviceDetails(
                device.id,
                device.fingerprint,
            )))
        })
        .child(device_icon(
            device.kind,
            if mobile { 42.0 } else { 44.0 },
            device.available,
        ))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap_1()
                .child(
                    text(device.name)
                        .number_of_lines(1)
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(theme::TEXT)),
                )
                .child(connection_tags),
        )
        .child(dynamic(move || {
            let _settings = state.settings.get();
            if state.is_favorite(device.id, &device.fingerprint) {
                icon(Icon::Star, 17.0, theme::PINK).into_element()
            } else {
                view().hidden().into_element()
            }
        }))
        .into_element()
}

pub fn connection_method_tags(candidates: &[ConnectionCandidate]) -> AnyElement {
    use crate::domain::ConnectivityMethod;

    let mut methods = candidates
        .iter()
        .map(|candidate| candidate.method)
        .collect::<Vec<_>>();
    methods.sort_by_key(|method| match method {
        ConnectivityMethod::LocalNetwork => 0,
        ConnectivityMethod::Internet => 1,
        ConnectivityMethod::WifiDirect => 2,
        ConnectivityMethod::Ethernet => 3,
        ConnectivityMethod::Hotspot => 4,
        ConnectivityMethod::UsbNetwork => 5,
    });
    methods.dedup();
    view()
        .flex_row()
        .gap(px(4.0))
        .children(methods.into_iter().map(|method| {
            let label = match method {
                ConnectivityMethod::LocalNetwork => {
                    t!("device.connection.local_network").to_string()
                }
                ConnectivityMethod::Internet => t!("device.connection.internet").to_string(),
                ConnectivityMethod::WifiDirect => t!("device.connection.wifi_direct").to_string(),
                ConnectivityMethod::Ethernet => t!("device.connection.ethernet").to_string(),
                ConnectivityMethod::Hotspot => t!("device.connection.hotspot").to_string(),
                ConnectivityMethod::UsbNetwork => t!("device.connection.usb_network").to_string(),
            };
            view()
                .rounded(px(7.0))
                .bg(theme::color(theme::SURFACE_HOVER))
                .px(px(6.0))
                .py(px(1.0))
                .child(
                    text(label)
                        .text_size(px(9.0))
                        .text_color(theme::color(theme::SECONDARY)),
                )
        }))
        .into_element()
}

pub(crate) fn device_icon(kind: DeviceKind, size: f32, available: bool) -> impl IntoElement {
    let (glyph, color) = match kind {
        DeviceKind::Phone => (Icon::Phone, theme::PINK),
        DeviceKind::Desktop => (Icon::Desktop, theme::ORANGE),
        DeviceKind::Laptop => (Icon::Laptop, theme::ORANGE),
        DeviceKind::Tablet => (Icon::Tablet, theme::LAVENDER),
        DeviceKind::Unknown => (Icon::Info, theme::TEXT),
    };
    view()
        .relative()
        .size(px(size))
        .items_center()
        .justify_center()
        .rounded(px(14.0))
        .bg(theme::color(theme::SURFACE_HOVER))
        .child(icon(glyph, size * 0.54, color))
        .child(
            view()
                .absolute()
                .right(px(2.0))
                .bottom(px(3.0))
                .size(px(7.0))
                .rounded_full()
                .bg(theme::color(if available {
                    theme::SUCCESS
                } else {
                    theme::MUTED
                })),
        )
}

mod device_list;
mod history_components;
mod transfer_actions;
mod transfer_components;
pub use device_list::{device_filter_tabs, device_is_selectable, devices_for_tab};
pub use history_components::{history_rows, recent_transfer_row};
pub use transfer_actions::transfer_actions;
pub use transfer_components::{
    empty_state, file_icon, filter_chip, history_filter_chip, search_input, settings_toggle,
    settings_toggle_with_action, transfer_card, transfer_filter_chip, transfer_rows,
};
