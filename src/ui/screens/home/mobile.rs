use crate::{
    app::{AppState, DialogKind, Page},
    ui::{
        icons::{Icon, icon},
        theme,
    },
};
use nsh_base::button;
use nsh_core::prelude::*;
use rust_i18n::t;

use super::{advertisement, network_banner};

pub fn mobile_home(state: AppState) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(18.0))
        .px(px(16.0))
        .pt(px(8.0))
        .pb(px(20.0))
        .child(view().flex_row().gap(px(10.0)).children([
            mobile_action(
                t!("home.send_files").to_string(),
                Icon::Upload,
                theme::LIME,
                move || super::super::super::send::open_flow(state),
            ),
            mobile_action(
                t!("home.connect").to_string(),
                Icon::Qr,
                theme::PINK,
                move || {
                    state.manual_connect_request.set(None);
                    state
                        .manual_connect_status
                        .set(crate::app::ManualConnectStatus::Idle);
                    state.dialog.set(Some(DialogKind::QrScanner));
                },
            ),
        ]))
        .child(view().flex_row().gap(px(9.0)).children([
            mobile_shortcut(
                state,
                t!("home.shortcuts.devices").to_string(),
                Icon::Desktop,
                theme::ORANGE,
                Some(Page::Devices),
                None,
            ),
            mobile_shortcut(
                state,
                t!("home.shortcuts.qr_code").to_string(),
                Icon::Qr,
                theme::LAVENDER,
                None,
                Some(DialogKind::Qr),
            ),
            mobile_shortcut(
                state,
                t!("home.shortcuts.history").to_string(),
                Icon::History,
                theme::BLUE,
                Some(Page::History),
                None,
            ),
            mobile_shortcut(
                state,
                t!("home.shortcuts.settings").to_string(),
                Icon::Settings,
                theme::LIME,
                Some(Page::Settings),
                None,
            ),
        ]))
        .child(network_banner::banner(true))
        .child(advertisement::mobile_banner(state))
}

fn mobile_action(
    label: String,
    glyph: Icon,
    accent: u32,
    action: impl Fn() + 'static,
) -> AnyElement {
    let foreground = theme::accent_foreground(accent);
    button()
        .px(px(14.0))
        .py(px(20.0))
        .flex_1()
        .min_w(px(0.0))
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(10.0))
        .rounded(px(26.0))
        .bg(theme::color(accent))
        .hover(|style| style.bg(theme::color(theme::accent_hover(accent))))
        .active(|style| style.bg(theme::color(theme::accent_pressed(accent))))
        .focus_visible(|style| style.opacity(0.9))
        .accessibility_label(label.clone())
        .on_press(action)
        .child(icon(glyph, 32.0, foreground))
        .child(
            text(label)
                .text_size(px(17.0))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::color(foreground)),
        )
        .into_element()
}

fn mobile_shortcut(
    state: AppState,
    label: String,
    glyph: Icon,
    accent: u32,
    page: Option<Page>,
    dialog: Option<DialogKind>,
) -> impl IntoElement {
    button()
        .px(px(16.0))
        .py(px(16.0))
        .flex_1()
        .min_w(px(0.0))
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .rounded(px(22.0))
        .bg(theme::color(accent))
        .hover(|style| style.bg(theme::color(theme::accent_hover(accent))))
        .active(|style| style.bg(theme::color(theme::accent_pressed(accent))))
        .accessibility_label(label.clone())
        .on_press(move || {
            if let Some(page) = page {
                state.page.set(page);
            }
            if let Some(dialog) = dialog {
                state.dialog.set(Some(dialog));
            }
        })
        .child(icon(glyph, 24.0, theme::accent_foreground(accent)))
        .child(
            text(label)
                .text_size(px(11.0))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::color(theme::accent_foreground(accent))),
        )
}
