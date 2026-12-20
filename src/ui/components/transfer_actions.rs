use nsh_base::button;
use nsh_core::prelude::*;
use rust_i18n::t;

use super::super::{
    icons::{Icon, icon},
    theme,
};

pub fn transfer_actions(
    paused: bool,
    compact: bool,
    on_toggle: impl Fn() + 'static,
    on_cancel: impl Fn() + 'static,
) -> impl IntoElement {
    let padding = if compact { 14.0 } else { 16.0 };
    view()
        .flex_row()
        .items_center()
        .gap(px(theme::TRANSFER_ACTION_GAP))
        .child(action_button(
            if paused { Icon::Play } else { Icon::Pause },
            if paused {
                t!("transfer.resume").to_string()
            } else {
                t!("transfer.pause").to_string()
            },
            false,
            padding,
            on_toggle,
        ))
        .child(action_button(
            Icon::Close,
            t!("transfer.cancel").to_string(),
            true,
            padding,
            on_cancel,
        ))
}

fn action_button(
    glyph: Icon,
    label: String,
    danger: bool,
    padding: f32,
    action: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .p(px(padding))
        .items_center()
        .justify_center()
        .rounded(px(10.0))
        .bg(theme::color(if danger {
            theme::TRANSFER_ACTION_DANGER
        } else {
            theme::SURFACE_ELEVATED
        }))
        .hover(|style| {
            style.bg(theme::color(if danger {
                theme::TRANSFER_ACTION_DANGER_HOVER
            } else {
                theme::SURFACE_HOVER
            }))
        })
        .active(|style| style.opacity(0.72))
        .focus_visible(|style| {
            style
                .border(px(1.0))
                .border_color(theme::color(theme::PRIMARY_LIGHT))
        })
        .accessibility_label(label)
        .on_press(action)
        .child(icon(
            glyph,
            theme::TRANSFER_ACTION_ICON_SIZE,
            if danger { theme::ERROR } else { theme::TEXT },
        ))
}
