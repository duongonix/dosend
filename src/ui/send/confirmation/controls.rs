use nsh_base::button;
use nsh_core::prelude::*;
use rust_i18n::t;

use crate::{
    app::AppState,
    ui::{
        icons::{Icon, icon},
        theme::{color, send_confirmation as tokens},
    },
};

use super::{
    super::{close_flow, start_transfer},
    items,
};

pub fn icon_button(
    glyph: Icon,
    label: String,
    action: impl Fn() + 'static,
) -> nsh_base::ButtonElement {
    button()
        .p(px(10.0))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .rounded(px(8.0))
        .hover(|style| style.bg(color(tokens::ROW_SEPARATOR)))
        .focus_visible(|style| {
            style
                .border(px(1.0))
                .border_color(color(tokens::SELECTED_BORDER))
        })
        .active(|style| style.opacity(0.7))
        .accessibility_label(label)
        .on_press(action)
        .child(icon(glyph, 18.0, tokens::TEXT))
}

pub fn secondary(
    label: String,
    glyph: Option<Icon>,
    action: impl Fn() + 'static,
) -> nsh_base::ButtonElement {
    button()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(10.0))
        .rounded_full()
        .bg(color(crate::ui::theme::ERROR))
        .hover(|style| {
            style.bg(color(crate::ui::theme::accent_hover(
                crate::ui::theme::ERROR,
            )))
        })
        .active(|style| {
            style.bg(color(crate::ui::theme::accent_pressed(
                crate::ui::theme::ERROR,
            )))
        })
        .accessibility_label(label.clone())
        .on_press(action)
        .child(
            glyph
                .map(|glyph| icon(glyph, 15.0, tokens::TEXT).into_element())
                .unwrap_or_else(|| view().hidden().into_element()),
        )
        .child(
            text(label)
                .number_of_lines(1)
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(color(0xFFFFFF)),
        )
}

pub fn neon_green(
    label: String,
    glyph: Option<Icon>,
    action: impl Fn() + 'static,
) -> nsh_base::ButtonElement {
    button()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(8.0))
        .rounded_full()
        .bg(color(crate::ui::theme::LIME))
        .hover(|style| {
            style.bg(color(crate::ui::theme::accent_hover(
                crate::ui::theme::LIME,
            )))
        })
        .active(|style| style.opacity(0.78))
        .accessibility_label(label.clone())
        .on_press(action)
        .child(
            glyph
                .map(|glyph| icon(glyph, 15.0, crate::ui::theme::DARK).into_element())
                .unwrap_or_else(|| view().hidden().into_element()),
        )
        .child(
            text(label)
                .number_of_lines(1)
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(crate::ui::theme::DARK)),
        )
}

pub fn footer(state: AppState) -> impl IntoElement {
    view()
        .w_full()
        .flex_col()
        .items_end()
        .gap(px(4.0))
        .flex_shrink_0()
        .pt(px(20.0))
        .child(
            view()
                .w_full()
                .flex_row()
                .items_center()
                .justify_end()
                .gap(px(10.0))
                .child(
                    secondary(t!("common.cancel").to_string(), None, move || {
                        close_flow(state)
                    })
                    .flex_shrink_0(),
                )
                .child(super::super::p2p_button::action(state))
                .child(dynamic(move || {
                    let enabled = state.can_send();
                    let label = if super::super::action_state::waiting_action(state)
                        == Some(super::super::action_state::SendAction::Local)
                    {
                        t!("request.waiting_button").to_string()
                    } else {
                        state
                            .send_draft
                            .with(|draft| items::send_label(draft, state.language.get().code()))
                    };
                    super::super::components::confirmation_primary_button(
                        label,
                        enabled,
                        move || start_transfer(state),
                    )
                    .test_id("send-request-submit")
                    .flex_shrink_0()
                    .hover(|style| {
                        style.bg(color(crate::ui::theme::accent_hover(
                            crate::ui::theme::LIME,
                        )))
                    })
                    .focus_visible(|style| {
                        style
                            .border(px(1.0))
                            .border_color(color(tokens::SELECTED_BORDER))
                    })
                    .into_element()
                })),
        )
        .child(super::super::p2p_button::status_hint(state))
}
