use crate::{
    app::AppState,
    ui::{
        icons::{Icon, icon},
        theme,
    },
};
use nsh_base::button;
use nsh_core::{element::input, prelude::*};
use rust_i18n::t;

use super::{add_text, back_to_content, close_flow, components};

pub fn desktop_dialog(state: AppState) -> AnyElement {
    let body = view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(14.0))
        .child(components::flow_header(
            t!("send.text_clipboard").to_string(),
            move || back_to_content(state),
            move || close_flow(state),
        ))
        .child(
            text(t!("text.prompt").to_string())
                .text_size(px(12.0))
                .text_color(theme::color(theme::SECONDARY)),
        )
        .child(composer_input(state, 206.0))
        .child(composer_tools(state))
        .child(character_count(state))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_end()
                .gap(px(10.0))
                .child(components::secondary_button(
                    t!("common.cancel").to_string(),
                    move || close_flow(state),
                ))
                .child(continue_button(state)),
        );
    components::desktop_dialog(state, body)
}

pub fn mobile_screen(state: AppState) -> AnyElement {
    components::mobile_page(
        view()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .child(mobile_header(state))
            .child(
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex_col()
                    .gap(px(12.0))
                    .px(px(16.0))
                    .child(
                        text(t!("text.prompt").to_string())
                            .text_size(px(14.0))
                            .text_color(theme::color(theme::SECONDARY)),
                    )
                    .child(composer_input(state, 260.0))
                    .child(composer_tools(state))
                    .child(character_count(state)),
            )
            .child(view().p(px(16.0)).child(continue_button(state))),
    )
    .into_element()
}

fn mobile_header(state: AppState) -> impl IntoElement {
    view()
        .h(px(58.0))
        .flex_row()
        .items_center()
        .gap_3()
        .px(px(16.0))
        .child(
            button()
                .p(px(11.0))
                .items_center()
                .justify_center()
                .rounded(px(12.0))
                .bg(theme::color(theme::SURFACE))
                .hover(|style| style.bg(theme::color(theme::SURFACE_HOVER)))
                .accessibility_label(t!("common.back").to_string())
                .on_press(move || back_to_content(state))
                .child(icon(Icon::ArrowLeft, 22.0, theme::TEXT)),
        )
        .child(
            text(t!("send.text_clipboard").to_string())
                .text_size(px(19.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::color(theme::TEXT)),
        )
}

fn composer_input(state: AppState, height: f32) -> impl IntoElement {
    input()
        .flex_1()
        .min_h(px(height))
        .p(px(13.0))
        .rounded(px(20.0))
        .bg(theme::color(theme::INPUT))
        .multiline(true)
        .default_value(state.text_payload.get())
        .placeholder(t!("text.type_or_paste").to_string())
        .placeholder_color(rgb(theme::SECONDARY))
        .text_color(theme::color(theme::TEXT))
        .on_change(move |value: &str| state.text_payload.set(value.to_owned()))
}

fn composer_tools(state: AppState) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(small_action(
                    t!("text.paste").to_string(),
                    Icon::Clipboard,
                    move || {
                        spawn(async move {
                            let value = clipboard_string().await;
                            if !value.is_empty() {
                                state.text_payload.set(value);
                            }
                        });
                    },
                ))
                .child(small_action(
                    t!("common.clear").to_string(),
                    Icon::Close,
                    move || {
                        state.text_payload.set(String::new());
                    },
                )),
        )
        .child(
            text(t!("text.utf8_payload").to_string())
                .text_size(px(10.0))
                .text_color(theme::color(theme::MUTED)),
        )
}

fn small_action(label: String, glyph: Icon, action: impl Fn() + 'static) -> impl IntoElement {
    button()
        .py(px(8.0))
        .flex_row()
        .items_center()
        .gap_1()
        .px(px(9.0))
        .rounded_full()
        .bg(theme::color(theme::SURFACE))
        .hover(|s| s.bg(theme::color(theme::SURFACE_HOVER)))
        .active(|s| s.opacity(0.72))
        .accessibility_label(label.clone())
        .on_press(action)
        .child(icon(glyph, 14.0, theme::PRIMARY_LIGHT))
        .child(
            text(label)
                .text_size(px(10.5))
                .text_color(theme::color(theme::SECONDARY)),
        )
}

fn character_count(state: AppState) -> impl IntoElement {
    dynamic(move || {
        let value = state.text_payload.get();
        let count = value.chars().count();
        text(t!("text.character_count", count = count, bytes = value.len()).to_string())
            .text_size(px(10.5))
            .text_color(theme::color(theme::SECONDARY))
    })
}

fn continue_button(state: AppState) -> AnyElement {
    let button = button()
        .relative()
        .px(px(16.0))
        .py(px(12.0))
        .flex_row()
        .items_center()
        .justify_center()
        .gap_2()
        .rounded_full()
        .bg(theme::color(theme::LIME))
        .hover(|style| style.bg(theme::color(theme::accent_hover(theme::LIME))))
        .accessibility_label(t!("common.continue").to_string())
        .on_press(move || add_text(state));
    button
        .child(
            text(t!("common.continue").to_string())
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::color(theme::DARK)),
        )
        .child(icon(Icon::ArrowRight, 17.0, theme::DARK))
        .into_element()
}
