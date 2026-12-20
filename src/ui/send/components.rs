use crate::{
    app::AppState,
    domain::send::{MetadataState, PayloadKind, SelectedItem, SendDraft},
    domain::{Device, DeviceKind},
    ui::{
        components::icon_button,
        icons::{Icon, icon},
        theme,
    },
};
use nsh_base::button;
use nsh_core::prelude::*;
use rust_i18n::t;

fn content_accent(glyph: Icon) -> u32 {
    match glyph {
        Icon::Folder => theme::ORANGE,
        Icon::Image | Icon::Video => theme::PINK,
        Icon::Clipboard => theme::LAVENDER,
        Icon::History => theme::BLUE,
        _ => theme::LIME,
    }
}

pub fn flow_header(
    title: impl Into<String>,
    back: impl Fn() + 'static,
    close: impl Fn() + 'static,
) -> impl IntoElement {
    let title = title.into();
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(icon_button(
            Icon::ArrowLeft,
            t!("common.back").to_string(),
            back,
        ))
        .child(
            text(title)
                .flex_1()
                .text_size(px(20.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::color(theme::TEXT)),
        )
        .child(icon_button(
            Icon::Close,
            t!("common.close").to_string(),
            close,
        ))
}

pub fn desktop_backdrop(state: AppState, content: impl IntoElement) -> AnyElement {
    view()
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
            super::handle_drop(state, &event.uris)
        })
        .child(content)
        .into_element()
}

pub fn desktop_dialog(state: AppState, content: impl IntoElement) -> AnyElement {
    desktop_backdrop(
        state,
        view()
            .w(px(464.0))
            .h(px(566.0))
            .max_w(relative(1.0))
            .max_h(relative(1.0))
            .flex_col()
            .gap(px(14.0))
            .p(px(18.0))
            .rounded(px(28.0))
            .bg(theme::color(theme::SURFACE_ELEVATED))
            .child(content),
    )
}

pub fn mobile_page(content: impl IntoElement) -> impl IntoElement {
    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .h_full()
        .bg(theme::color(theme::BACKGROUND))
        .child(content)
}

pub fn content_card(
    title: impl Into<String>,
    description: impl Into<String>,
    glyph: Icon,
    action: impl Fn() + 'static,
) -> AnyElement {
    let title = title.into();
    let description = description.into();
    let accent = content_accent(glyph);
    let foreground = theme::accent_foreground(accent);
    button()
        .relative()
        .flex_1()
        .min_w(px(0.0))
        .h(px(104.0))
        .flex_col()
        .items_start()
        .gap(px(7.0))
        .p(px(14.0))
        .rounded(px(24.0))
        .bg(theme::color(accent))
        .hover(|s| s.bg(theme::color(theme::accent_hover(accent))))
        .active(|s| s.opacity(0.78))
        .accessibility_label(title.clone())
        .on_press(action)
        .child(icon(glyph, 29.0, foreground))
        .child(
            text(title)
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::color(foreground)),
        )
        .child(
            text(description)
                .text_size(px(11.0))
                .text_color(theme::color(foreground)),
        )
        .into_element()
}

pub fn mobile_content_card(
    title: impl Into<String>,
    description: impl Into<String>,
    glyph: Icon,
    action: impl Fn() + 'static,
) -> impl IntoElement {
    let title = title.into();
    let description = description.into();
    button()
        .py(px(13.0))
        .flex_row()
        .items_center()
        .gap_3()
        .px(px(13.0))
        .rounded(px(24.0))
        .bg(theme::color(theme::SURFACE))
        .hover(|style| style.bg(theme::color(theme::SURFACE_HOVER)))
        .accessibility_label(title.clone())
        .on_press(action)
        .child(
            view()
                .size(px(50.0))
                .items_center()
                .justify_center()
                .rounded(px(16.0))
                .bg(theme::color(content_accent(glyph)))
                .child(icon(
                    glyph,
                    27.0,
                    theme::accent_foreground(content_accent(glyph)),
                )),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(4.0))
                .child(
                    text(title)
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(theme::TEXT)),
                )
                .child(
                    text(description)
                        .text_size(px(11.0))
                        .text_color(theme::color(theme::SECONDARY)),
                ),
        )
        .child(icon(Icon::ChevronRight, 18.0, theme::SECONDARY))
}

pub fn file_icon(kind: PayloadKind, size: f32) -> impl IntoElement {
    let glyph = match kind {
        PayloadKind::Directory => Icon::Folder,
        PayloadKind::Image => Icon::Image,
        PayloadKind::Video => Icon::Video,
        PayloadKind::Audio => Icon::Audio,
        PayloadKind::Archive => Icon::Archive,
        PayloadKind::Document | PayloadKind::Text => Icon::FileText,
        PayloadKind::File | PayloadKind::Unknown => Icon::File,
    };
    view()
        .flex_shrink_0()
        .size(px(size))
        .items_center()
        .justify_center()
        .rounded(px(9.0))
        .bg(theme::color(theme::SURFACE_HOVER))
        .child(icon(glyph, size * 0.54, theme::ORANGE))
}

pub fn file_row(state: AppState, item: SelectedItem, mobile: bool) -> impl IntoElement {
    let id = item.id;
    view()
        .test_id(&format!("mobile-selected-item-{}", id.0))
        .flex_shrink_0()
        .h(px(if mobile {
            theme::FILE_ROW_MOBILE_HEIGHT
        } else {
            theme::FILE_ROW_DESKTOP_HEIGHT
        }))
        .flex_row()
        .items_center()
        .gap_2()
        .px(px(8.0))
        .border_color(theme::color(theme::BORDER_SUBTLE))
        .child(file_icon(
            item.kind,
            if mobile {
                theme::FILE_ICON_MOBILE_SIZE
            } else {
                34.0
            },
        ))
        .child(
            text(if item.kind == PayloadKind::Text {
                t!("send.text_message").to_string()
            } else {
                item.display_name.clone()
            })
            .flex_1()
            .min_w(px(0.0))
            .number_of_lines(1)
            .text_overflow(nsh_core::EllipsizeMode::Tail)
            .text_size(px(12.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme::color(theme::TEXT)),
        )
        .child(
            text(item_size(&item))
                .w(px(74.0))
                .flex_shrink_0()
                .number_of_lines(1)
                .text_right()
                .text_size(px(11.0))
                .text_color(theme::color(theme::SECONDARY)),
        )
        .child(
            button()
                .test_id(&format!("remove-selected-item-{}", id.0))
                .disabled(move || {
                    state
                        .request_state
                        .with(crate::domain::request::RequestState::blocks_submission)
                })
                .p(px((theme::FILE_REMOVE_TARGET_SIZE - 16.0) / 2.0))
                .items_center()
                .justify_center()
                .rounded(px(8.0))
                .hover(|s| s.bg(theme::color(theme::SURFACE_HOVER)))
                .active(|s| s.opacity(0.72))
                .accessibility_label(t!("send.remove_item").to_string())
                .on_press(move || super::remove_item(state, id))
                .child(icon(Icon::Close, 16.0, theme::SECONDARY)),
        )
}

pub fn device_row(state: AppState, device: Device) -> impl IntoElement {
    let draft = state.send_draft;
    let connection_tags =
        crate::ui::components::connection_method_tags(&device.connection_candidates);
    button()
        .disabled(move || {
            !crate::ui::components::device_is_selectable(state, device.id, device.fingerprint)
                || state
                    .request_state
                    .with(crate::domain::request::RequestState::blocks_submission)
        })
        .py(px(10.0))
        .flex_row()
        .items_center()
        .gap_3()
        .px(px(10.0))
        .rounded(px(22.0))
        .bg(move || {
            theme::color(if draft.get().selected_device == Some(device.id) {
                theme::SURFACE_SELECTED
            } else {
                theme::SURFACE
            })
        })
        .border_color(move || {
            theme::color(if draft.get().selected_device == Some(device.id) {
                theme::PRIMARY_LIGHT
            } else {
                theme::BORDER_SUBTLE
            })
        })
        .hover(move |s| {
            s.bg(move || {
                theme::color(if draft.get().selected_device == Some(device.id) {
                    theme::accent_hover(theme::SURFACE_SELECTED)
                } else {
                    theme::SURFACE_HOVER
                })
            })
        })
        .accessibility_label(t!("devices.send_to", device = device.name).to_string())
        .on_press(move || {
            if crate::ui::components::device_is_selectable(state, device.id, device.fingerprint) {
                crate::app::requests::select_recipient(state, device.id);
            }
        })
        .child(device_glyph(device.kind))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(2.0))
                .child(
                    text(device.name)
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || {
                            theme::color(if draft.get().selected_device == Some(device.id) {
                                theme::DARK
                            } else {
                                theme::TEXT
                            })
                        }),
                )
                .child(connection_tags),
        )
        .child(dynamic(move || {
            if draft.get().selected_device == Some(device.id) {
                icon(Icon::CheckCircle, 18.0, theme::DARK).into_element()
            } else {
                icon(Icon::Circle, 18.0, theme::MUTED).into_element()
            }
        }))
}

pub fn primary_button(
    label: impl Into<String>,
    enabled: bool,
    action: impl Fn() + 'static,
) -> AnyElement {
    primary_button_variant(label.into(), enabled, action, false).into_element()
}

pub fn confirmation_primary_button(
    label: String,
    enabled: bool,
    action: impl Fn() + 'static,
) -> nsh_base::ButtonElement {
    primary_button_variant(label, enabled, action, true)
}

pub(super) fn primary_button_variant(
    label: String,
    enabled: bool,
    action: impl Fn() + 'static,
    compact: bool,
) -> nsh_base::ButtonElement {
    use crate::ui::theme::send_confirmation as tokens;
    let muted = if compact {
        tokens::DISABLED_TEXT
    } else {
        theme::MUTED
    };
    let button = button()
        .relative()
        .flex_shrink_0()
        .px(px(16.0))
        .py(px(if compact { 8.0 } else { 10.0 }))
        .flex_row()
        .items_center()
        .justify_center()
        .gap_2()
        .rounded_full()
        .bg(theme::color(if enabled {
            theme::LIME
        } else {
            tokens::DISABLED
        }))
        .hover(|s| {
            s.bg(theme::color(if enabled {
                theme::accent_hover(theme::LIME)
            } else {
                tokens::DISABLED
            }))
        })
        .active(|s| s.opacity(0.75))
        .accessibility_label(label.clone())
        .disabled(!enabled)
        .on_press(action);
    button
        .child(icon(
            Icon::Send,
            if compact { 18.0 } else { 16.0 },
            if enabled { theme::DARK } else { muted },
        ))
        .child(
            text(label)
                .text_size(px(if compact { 13.0 } else { 12.5 }))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::color(if enabled { theme::DARK } else { muted })),
        )
}

pub fn secondary_button(label: impl Into<String>, action: impl Fn() + 'static) -> AnyElement {
    let label = label.into();
    button()
        .flex_shrink_0()
        .px(px(16.0))
        .py(px(11.0))
        .flex_row()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(theme::color(theme::ERROR))
        .hover(|s| s.bg(theme::color(theme::TRANSFER_ACTION_DANGER_HOVER)))
        .active(|s| s.opacity(0.75))
        .accessibility_label(label.clone())
        .on_press(action)
        .child(
            text(label)
                .text_size(px(12.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::color(0xFFFFFF)),
        )
        .into_element()
}

pub fn empty_files() -> impl IntoElement {
    view()
        .h(px(86.0))
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1()
        .child(icon(Icon::File, 22.0, theme::MUTED))
        .child(
            text(t!("send.no_items_yet").to_string())
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::color(theme::SECONDARY)),
        )
}

pub fn draft_size(draft: &SendDraft) -> String {
    let size = draft.total_size();
    if size.unknown_count == 0 {
        crate::domain::send::format_size(size.known_bytes)
    } else if draft.has_pending_metadata() {
        if size.known_bytes == 0 {
            t!("files.calculating_size").to_string()
        } else {
            format!(
                "{} + {} {}",
                crate::domain::send::format_size(size.known_bytes),
                size.unknown_count,
                t!("files.unknown")
            )
        }
    } else if size.known_bytes == 0 {
        t!("files.size_unavailable").to_string()
    } else {
        format!(
            "{} + {}",
            crate::domain::send::format_size(size.known_bytes),
            t!("files.unavailable_count", count = size.unknown_count)
        )
    }
}

pub fn item_size(item: &SelectedItem) -> String {
    match (&item.metadata_state, item.size_bytes) {
        (MetadataState::Pending, _) => t!("files.calculating_size").to_string(),
        (MetadataState::Failed(_), _) => t!("files.unavailable").to_string(),
        (MetadataState::Partial, Some(bytes)) => {
            format!(
                "≥ {} · {}",
                crate::domain::send::format_size(bytes),
                t!("files.partial")
            )
        }
        (_, Some(bytes)) => crate::domain::send::format_size(bytes),
        (_, None) => t!("files.size_unavailable").to_string(),
    }
}

fn device_glyph(kind: DeviceKind) -> impl IntoElement {
    let (glyph, color) = match kind {
        DeviceKind::Phone => (Icon::Phone, theme::PINK),
        DeviceKind::Desktop | DeviceKind::Laptop => (Icon::Monitor, theme::ORANGE),
        DeviceKind::Tablet => (Icon::Tablet, theme::LAVENDER),
        DeviceKind::Unknown => (Icon::Info, theme::TEXT),
    };
    view()
        .size(px(38.0))
        .items_center()
        .justify_center()
        .rounded(px(14.0))
        .bg(theme::color(theme::SURFACE_HOVER))
        .child(icon(glyph, 22.0, color))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::domain::send::{MetadataState, SelectedItem, SendDraft};
    use rust_i18n::t;

    use super::draft_size;

    #[test]
    fn failed_metadata_stops_showing_calculating_size() {
        let mut item = SelectedItem::pending_path(PathBuf::from("failed.txt"), false);
        item.metadata_state = MetadataState::Failed("scan failed".to_owned());
        let mut draft = SendDraft::default();
        draft.items.push(item);

        assert_eq!(draft_size(&draft), t!("files.size_unavailable").to_string());
    }

    #[test]
    fn pending_metadata_keeps_the_loading_label_while_worker_runs() {
        let item = SelectedItem::pending_path(PathBuf::from("pending.txt"), false);
        let mut draft = SendDraft::default();
        draft.items.push(item);

        assert_eq!(draft_size(&draft), t!("files.calculating_size").to_string());
    }
}
