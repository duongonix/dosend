use crate::{
    app::{AppState, Page},
    ui::{
        components::brand,
        dialogs::dialog_layer,
        icons::{Icon, icon},
        screens, theme,
    },
};
use nsh_core::prelude::*;
use rust_i18n::t;

pub const TOPBAR_HEIGHT: f32 = 44.0;
pub const TABS_HEIGHT: f32 = 56.0;
pub const CHROME_HEIGHT: f32 = TOPBAR_HEIGHT + TABS_HEIGHT;
pub const DESKTOP_MAX_WIDTH: f32 = 800.0;

pub fn window_attributes() -> nsh_core::desktop::WindowAttributes {
    let mut attributes = nsh_core::desktop::WindowAttributes::default();
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        attributes.min_size = Some(Some(nsh_core::Size {
            width: px(700.0),
            height: px(1.0),
        }));
    }
    if cfg!(target_os = "windows") {
        let mut title_bar = nsh_core::desktop::TitleBarOptions::default();
        title_bar.style = nsh_core::desktop::TitleBarStyle::Hidden;
        title_bar.height = Some(px(TOPBAR_HEIGHT));
        attributes.title_bar = Some(title_bar);
    }
    attributes
}

pub fn desktop_layout(state: AppState) -> impl IntoElement {
    let has_approved = computed(move || state.approved_transfer.with(|s| s.is_some()));
    view()
        .test_id("desktop-shell")
        .relative()
        .flex_col()
        .flex_1()
        .w_full()
        .h_full()
        .items_center()
        .bg(theme::color(theme::BACKGROUND))
        .on_key_down(move |event: &nsh_core::element::KeyEvent| {
            if event.key.as_ref() == "Escape"
                && state.dialog.get_untracked().is_some()
                && !state.picker_open.get_untracked()
            {
                if matches!(
                    state.update.get_untracked(),
                    crate::services::updates::UpdateState::Installing(_)
                ) {
                    return;
                }
                if state.send_flow.get().is_some() {
                    super::send::close_flow(state);
                } else if state.dialog.get_untracked()
                    == Some(crate::app::DialogKind::PinVerification)
                {
                    state.cancel_sender_pin();
                } else {
                    state.dialog.set(None);
                }
            }
        })
        .child(
            view()
                .test_id("desktop-topbar")
                .w_full()
                .h(px(TOPBAR_HEIGHT))
                .flex_shrink_0()
                .flex_row()
                .items_center()
                .gap(px(11.0))
                .pl(px(15.0))
                .pr(move || px(nsh_core::element::desktop::title_bar().right.0 + 12.0))
                .bg(theme::color(theme::BACKGROUND))
                .window_drag(cfg!(target_os = "windows"))
                .child(brand(26.0))
                .child(view().flex_1())
                .child(super::updates::header_button(state))
                .child(
                    nsh_base::button()
                        .test_id("desktop-app-info")
                        .p(px(8.0))
                        .items_center()
                        .justify_center()
                        .rounded(px(9.0))
                        .hover(|style| style.bg(theme::color(theme::SURFACE_HOVER)))
                        .accessibility_label(t!("dialogs.app_info_title").to_string())
                        .on_press(move || state.dialog.set(Some(crate::app::DialogKind::AppInfo)))
                        .child(icon(Icon::Info, 17.0, theme::SECONDARY)),
                ),
        )
        .child(
            view()
                .relative()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .max_w(px(DESKTOP_MAX_WIDTH))
                .child(navigation_tabs(state))
                .child(
                    view()
                        .test_id("desktop-content")
                        .relative()
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .child(dynamic(move || {
                            if state.page.get() == Page::Transfers
                                && has_approved.get()
                                && state.transfer_details_open.get()
                            {
                                super::send::approved::screen(state)
                            } else {
                                scroll()
                                    .flex_1()
                                    .h_full()
                                    .child(dynamic(move || screens::desktop_screen(state)))
                                    .into_element()
                            }
                        }))
                        .child(super::send::desktop_drop_overlay(state)),
                ),
        )
        .on_file_drag_enter(move |_: &nsh_core::element::FileDragEvent| {
            state.send_drop_active.set(true)
        })
        .on_file_drag_leave(move || state.send_drop_active.set(false))
        .on_file_drop(move |event: &nsh_core::element::FileDropEvent| {
            super::send::handle_drop(state, &event.uris)
        })
        .child(dialog_layer(state))
}

fn navigation_tabs(state: AppState) -> impl IntoElement {
    nsh_base::tabs()
        .test_id("desktop-navigation-tabs")
        .accessibility_label(t!("nav.navigation").to_string())
        .orientation(nsh_core::geometry::Axis::Horizontal)
        .flex_row()
        .flex_shrink_0()
        .h(px(TABS_HEIGHT))
        .items_center()
        .gap(px(10.0))
        .px(px(24.0))
        .bg(theme::color(theme::BACKGROUND))
        .children([
            navigation_tab(state, Page::Home, "home", Icon::Home),
            navigation_tab(state, Page::Transfers, "transfers", Icon::Upload),
            navigation_tab(state, Page::History, "history", Icon::History),
            navigation_tab(state, Page::Devices, "devices", Icon::Desktop),
            navigation_tab(state, Page::Settings, "settings", Icon::Settings),
        ])
}

fn navigation_tab(state: AppState, page: Page, key: &'static str, glyph: Icon) -> AnyElement {
    let translation_key = format!("nav.{key}");
    let label = t!(translation_key.as_str()).to_string();
    nsh_base::tab()
        .test_id(&format!("desktop-tab-{key}"))
        .selected(move || state.page.get() == page)
        .on_press(move |_: &()| state.page.set(page))
        .accessibility_label(label.clone())
        .relative()
        .h(px(theme::DESKTOP_TAB_HEIGHT))
        .flex_1()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(9.0))
        .px(px(8.0))
        .rounded_full()
        .bg(move || {
            theme::color(if state.page.get() == page {
                theme::LIME
            } else {
                theme::SURFACE
            })
        })
        .text_color(move || {
            theme::color(if state.page.get() == page {
                theme::DARK
            } else {
                theme::TEXT
            })
        })
        .hover(move |style| {
            style.bg(move || {
                theme::color(if state.page.get() == page {
                    theme::accent_hover(theme::LIME)
                } else {
                    theme::SURFACE_HOVER
                })
            })
        })
        .focus_visible(|style| {
            style
                .border(px(2.0))
                .border_color(theme::color(theme::FOCUS))
        })
        .child(when(
            move || nsh_core::element::window().width.0 >= 700.0,
            move || {
                dynamic(move || {
                    icon(
                        glyph,
                        19.0,
                        if state.page.get() == page {
                            0x000000
                        } else {
                            0xFFFFFF
                        },
                    )
                })
            },
        ))
        .child(
            text(label)
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .text_size(px(14.0))
                .font_weight(FontWeight::BOLD)
                .text_color(move || {
                    theme::color(if state.page.get() == page {
                        theme::DARK
                    } else {
                        theme::TEXT
                    })
                }),
        )
        .into_element()
}
