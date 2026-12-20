//! Compact desktop confirmation; mobile keeps its existing composition.
mod controls;
mod devices;
mod items;

#[cfg(test)]
mod tests;

use nsh_core::prelude::*;
use rust_i18n::t;

use crate::{
    app::AppState,
    ui::theme::{color, send_confirmation as tokens},
};

use super::{back_to_content, close_flow, components};

pub fn desktop_dialog(state: AppState) -> AnyElement {
    let panel = view()
        .test_id("send-confirmation")
        .w(px(tokens::WIDTH))
        .max_w(relative(1.0))
        .h(move || {
            let files = state
                .send_draft
                .with(|draft| items::list_height(draft.items.len()));
            let peers = devices::list_height(state);
            let disconnected = if state
                .send_draft
                .with(|draft| draft.selected_device.is_some())
                && !state.recipient_available()
            {
                28.0
            } else {
                0.0
            };
            // Only the file viewport shrinks when the window has less room.
            px((271.0 + files + peers + disconnected)
                .min((nsh_core::element::window().height.0 - 36.0).max(180.0)))
        })
        .max_h(relative(1.0))
        .flex_col()
        .px(px(tokens::PADDING))
        .pt(px(12.0))
        .pb(px(14.0))
        .rounded(px(tokens::RADIUS))
        .bg(color(tokens::BACKGROUND))
        .overflow_hidden()
        .child(header(state))
        .child(
            view()
                .test_id("send-confirmation-body")
                .flex_1()
                .min_h(px(0.0))
                .mt(px(10.0))
                .child(
                    view()
                        .flex_col()
                        .flex_1()
                        .min_h(px(0.0))
                        .child(items::section(state))
                        .child(view().h(px(1.0)).my(px(8.0)).bg(color(tokens::DIVIDER)))
                        .child(devices::section(state)),
                ),
        )
        .child(controls::footer(state));

    components::desktop_backdrop(state, panel)
}

fn header(state: AppState) -> impl IntoElement {
    view()
        .h(px(tokens::HEADER_HEIGHT))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(controls::icon_button(
            crate::ui::icons::Icon::ArrowLeft,
            t!("common.back").to_string(),
            move || back_to_content(state),
        ))
        .child(
            text(t!("send.content_title").to_string())
                .flex_1()
                .text_size(px(19.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(tokens::TEXT)),
        )
        .child(controls::icon_button(
            crate::ui::icons::Icon::Close,
            t!("common.close").to_string(),
            move || close_flow(state),
        ))
}
