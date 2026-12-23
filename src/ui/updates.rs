use crate::{
    app::{AppState, DialogKind},
    services::updates::{self, UpdateState},
    ui::{
        icons::{Icon, icon},
        theme,
    },
};
use nsh_core::prelude::*;
use rust_i18n::t;

pub fn header_button(state: AppState) -> AnyElement {
    dynamic(move || {
        if matches!(state.update.get(), UpdateState::Idle) {
            return view().hidden().into_element();
        }
        nsh_base::button()
            .test_id("desktop-app-update")
            .p(px(8.0))
            .items_center()
            .justify_center()
            .rounded(px(9.0))
            .bg(theme::color(theme::LIME))
            .hover(|s| s.bg(theme::color(theme::accent_hover(theme::LIME))))
            .accessibility_label(t!("updates.title").to_string())
            .on_press(move || state.dialog.set(Some(DialogKind::AppUpdate)))
            .child(icon(Icon::Download, 17.0, theme::DARK))
            .into_element()
    })
    .into_element()
}

pub fn body(state: AppState) -> AnyElement {
    dynamic(move || {
        let (release, failed) = match state.update.get() {
            UpdateState::Ready { release, failed } => (release, failed),
            UpdateState::Installing(release) => (release, false),
            UpdateState::Idle => return view().hidden().into_element(),
        };
        let manual = release.package.is_none();
        let transfer_busy =
            state.active_transfer.get().is_some() || state.approved_transfer.get().is_some();
        view()
            .flex_col()
            .gap_3()
            .child(
                text(format!("{} {}", t!("updates.version"), release.version))
                    .text_size(px(16.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::color(theme::LIME)),
            )
            .child(
                text(t!("updates.changes").to_string())
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::color(theme::TEXT)),
            )
            .child(
                scroll().max_h(px(260.0)).child(
                    text(if release.notes.trim().is_empty() {
                        t!("updates.no_notes").to_string()
                    } else {
                        release.notes
                    })
                    .text_size(px(13.0))
                    .text_color(theme::color(theme::SECONDARY)),
                ),
            )
            .child(if failed || manual || transfer_busy {
                text(if failed {
                    t!("updates.failed").to_string()
                } else if transfer_busy {
                    t!("updates.transfer_busy").to_string()
                } else {
                    t!("updates.manual").to_string()
                })
                .text_size(px(12.0))
                .text_color(theme::color(theme::SECONDARY))
                .into_element()
            } else {
                view().hidden().into_element()
            })
            .into_element()
    })
    .into_element()
}

pub fn actions(state: AppState) -> AnyElement {
    dynamic(move || {
        let (release, installing) = match state.update.get() {
            UpdateState::Ready { release, .. } => (release, false),
            UpdateState::Installing(release) => (release, true),
            UpdateState::Idle => return view().hidden().into_element(),
        };
        let manual = release.package.is_none();
        let page = release.page;
        let transfer_busy =
            state.active_transfer.get().is_some() || state.approved_transfer.get().is_some();
        view()
            .w_full()
            .flex_row()
            .justify_end()
            .items_center()
            .gap_2()
            .child(if installing {
                view().hidden().into_element()
            } else {
                super::dialogs::secondary_button(t!("common.cancel").to_string(), move || {
                    state.dialog.set(None);
                })
                .into_element()
            })
            .child(super::dialogs::primary_button(
                if installing {
                    t!("updates.installing").to_string()
                } else if manual {
                    t!("updates.open_release").to_string()
                } else {
                    t!("updates.update").to_string()
                },
                !installing && (manual || !transfer_busy),
                false,
                move || {
                    if manual {
                        let page = page.clone();
                        spawn(async move {
                            let _ = nsh_core::element::open_url(page).await;
                        });
                    } else {
                        updates::start(state);
                    }
                },
            ))
            .into_element()
    })
    .into_element()
}
