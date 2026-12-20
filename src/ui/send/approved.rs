//! Accepted request presentation backed by the file-transfer engine.
mod rows;
mod visuals;

use crate::{
    app::{AppState, Page},
    ui::{
        components::{brand, centered_full_page},
        icons::{Icon, icon},
        theme,
    },
};
use nsh_base::button;
use nsh_core::prelude::*;
use rust_i18n::t;

pub fn screen(state: AppState) -> AnyElement {
    screen_with_layout(state, cfg!(any(target_os = "android", target_os = "ios")))
}

pub fn screen_with_layout(state: AppState, mobile: bool) -> AnyElement {
    let session_id = computed(move || {
        state
            .approved_transfer
            .with(|session| session.as_ref().map(|session| session.request.request_id))
    });
    centered_full_page(dynamic(move || {
        let _session_id = session_id.get();
        let Some(approved) = state.approved_transfer.get_untracked() else {
            return view().into_element();
        };
        let receiving = approved.receiving;
        let request = approved.request;
        view()
            .test_id("approved-transfer")
            .flex_col()
            .w_full()
            .h_full()
            .flex_1()
            .min_h(px(0.0))
            .p(px(if mobile { 16.0 } else { 24.0 }))
            .gap(px(if mobile { 12.0 } else { 14.0 }))
            .bg(theme::color(theme::BACKGROUND))
            .child(if mobile {
                mobile_header(state)
            } else {
                view().into_element()
            })
            .child(dynamic(move || {
                state
                    .approved_transfer
                    .get()
                    .map(|session| {
                        visuals::hero(
                            &session.request,
                            &session.progress,
                            session.receiving,
                            mobile,
                        )
                    })
                    .unwrap_or_else(|| view().into_element())
            }))
            .child(rows::list(
                state,
                request.items,
                request.total_size,
                receiving,
                mobile,
            ))
            .child(footer(state, mobile))
            .into_element()
    }))
    .into_element()
}

fn mobile_header(state: AppState) -> AnyElement {
    view()
        .h(px(44.0))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .justify_between()
        .child(brand(30.0))
        .child(
            button()
                .p(px(9.5))
                .rounded_full()
                .hover(|style| style.bg(theme::color(theme::SURFACE_HOVER)))
                .items_center()
                .justify_center()
                .accessibility_label(t!("common.back").to_string())
                .on_press(move || back_to_transfers(state))
                .child(icon(Icon::ArrowLeft, 21.0, theme::TEXT)),
        )
        .into_element()
}

fn footer(state: AppState, mobile: bool) -> AnyElement {
    dynamic(move || {
        let status = state
            .approved_transfer
            .with(|session| session.as_ref().map(|session| session.progress.status));
        if status.is_some_and(crate::domain::transfer::Status::is_terminal) {
            return view()
                .w_full()
                .h(px(48.0))
                .flex_row()
                .items_center()
                .justify_end()
                .child(
                    button()
                        .test_id("transfer-done")
                        .px_5()
                        .py_3()
                        .flex_shrink_0()
                        .rounded_full()
                        .bg(theme::color(theme::LIME))
                        .hover(|style| style.bg(theme::color(theme::accent_hover(theme::LIME))))
                        .accessibility_label(t!("common.done").to_string())
                        .on_press(move || {
                            state.approved_transfer.set(None);
                            state.request_state.set(Default::default());
                            state.request_attempt.set(None);
                            state.send_flow.set(None);
                            state.page.set(Page::Home);
                        })
                        .child(
                            text(t!("common.done").to_string())
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme::color(theme::DARK)),
                        ),
                )
                .into_element();
        }

        let paused = status == Some(crate::domain::transfer::Status::Paused);
        view()
            .test_id("transfer-actions")
            .w_full()
            .h(px(48.0))
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .justify_end()
            .gap(px(if mobile { 9.0 } else { 11.0 }))
            .child(action(
                if paused {
                    "transfer_screen.resume_all"
                } else {
                    "transfer_screen.pause_all"
                },
                if paused { Icon::Play } else { Icon::Pause },
                mobile,
            ))
            .child(action("transfer_screen.stop_all", Icon::Stop, mobile))
            .into_element()
    })
    .into_element()
}

fn action(key: &'static str, glyph: Icon, mobile: bool) -> AnyElement {
    button()
        .test_id(key)
        .disabled(true)
        .flex_shrink_0()
        .py(px(12.0))
        .px(px(if mobile { 16.0 } else { 22.0 }))
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(if mobile { 7.0 } else { 9.0 }))
        .rounded_full()
        .bg(theme::color(if key == "transfer_screen.stop_all" {
            theme::PINK
        } else {
            theme::LIME
        }))
        .accessibility_label(t!(key).to_string())
        .child(icon(glyph, 19.0, theme::DARK))
        .child(
            text(t!(key).to_string())
                .text_size(px(if mobile { 14.0 } else { 15.0 }))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::color(theme::DARK)),
        )
        .into_element()
}

fn back_to_transfers(state: AppState) {
    state.send_flow.set(None);
    state.transfer_details_open.set(false);
    state.page.set(Page::Transfers);
}
