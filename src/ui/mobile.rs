use crate::{
    app::{AppState, DialogKind, Page},
    ui::{
        components::{brand, icon_button},
        dialogs::dialog_layer,
        icons::Icon,
        screens, theme,
    },
};
use nsh_core::prelude::*;
use rust_i18n::t;

pub fn mobile_layout(state: AppState) -> impl IntoElement {
    view()
        .relative()
        .flex_1()
        .h_full()
        .child(dynamic(move || {
            if state.send_flow.get().is_some() {
                view()
                    .flex_col()
                    .flex_1()
                    .h_full()
                    .p_safe_area()
                    .bg(theme::color(theme::BACKGROUND))
                    .child(super::send::mobile_flow(state))
                    .into_element()
            } else {
                regular_mobile_layout(state).into_element()
            }
        }))
        .child(dialog_layer(state))
        .into_element()
}

fn regular_mobile_layout(state: AppState) -> impl IntoElement {
    view()
        .flex_col()
        .flex_1()
        .h_full()
        .p_safe_area()
        .bg(theme::color(theme::BACKGROUND))
        .child(
            view()
                .h(px(56.0))
                .flex_row()
                .items_center()
                .justify_between()
                .px(px(16.0))
                .child(brand(32.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(super::updates::header_button(state))
                        .child(icon_button(
                            Icon::Info,
                            t!("dialogs.app_info_title").to_string(),
                            move || state.dialog.set(Some(DialogKind::AppInfo)),
                        )),
                ),
        )
        .child(
            scroll()
                .flex_1()
                .child(dynamic(move || screens::mobile_screen(state))),
        )
        .child(bottom_navigation(state))
}

fn bottom_navigation(state: AppState) -> impl IntoElement {
    view()
        .h(px(70.0))
        .flex_row()
        .items_center()
        .justify_between()
        .mx(px(16.0))
        .mb(px(8.0))
        .px(px(6.0))
        .rounded_full()
        .bg(theme::color(theme::SURFACE))
        .child(bottom_item(
            state,
            Page::Home,
            t!("nav.home").to_string(),
            Icon::Home,
        ))
        .child(bottom_item(
            state,
            Page::Transfers,
            t!("nav.transfers").to_string(),
            Icon::Upload,
        ))
        .child(bottom_item(
            state,
            Page::Settings,
            t!("nav.settings").to_string(),
            Icon::Settings,
        ))
}

fn bottom_item(state: AppState, page: Page, label: String, glyph: Icon) -> impl IntoElement {
    nsh_base::tab()
        .flex_1()
        .min_w(px(0.0))
        .selected(move || state.page.get() == page)
        .on_press(move |_: &()| state.page.set(page))
        .px(px(10.0))
        .py(px(8.0))
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1()
        .rounded_full()
        .bg(move || {
            theme::color(if state.page.get() == page {
                theme::LIME
            } else {
                theme::SURFACE
            })
        })
        .hover(move |style| {
            style.bg(move || {
                let active = state.page.get() == page;
                theme::color(if active {
                    theme::accent_hover(theme::LIME)
                } else {
                    theme::SURFACE_HOVER
                })
            })
        })
        .active(|s| s.opacity(0.82))
        .accessibility_label(label.clone())
        .on_press(move || state.page.set(page))
        .child(dynamic(move || {
            let active = state.page.get() == page;
            super::icons::icon(glyph, 21.0, if active { 0x000000 } else { 0xFFFFFF })
        }))
        .child(
            text(label)
                .text_size(px(10.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    theme::color(if state.page.get() == page {
                        theme::DARK
                    } else {
                        theme::TEXT
                    })
                }),
        )
}
