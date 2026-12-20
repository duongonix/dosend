use crate::app::{AppState, DialogKind, HistoryFilter, TransferFilter};
use nsh_core::prelude::*;
use rust_i18n::t;

use super::super::{
    components::{
        history_filter_chip, history_rows, page_heading, quiet_link, search_input, section_heading,
        transfer_filter_chip, transfer_rows,
    },
    icons::{Icon, icon},
    theme,
};
pub(super) fn transfers_screen(state: AppState, mobile: bool) -> impl IntoElement {
    let has_approved = computed(move || state.approved_transfer.with(|s| s.is_some()));
    let has_active = computed(move || state.active_transfer.with(|s| s.is_some()));
    super::super::components::centered_full_page(dynamic(move || {
        if has_approved.get() && state.transfer_details_open.get() {
            super::super::send::approved::screen(state)
        } else if has_approved.get() {
            let Some(session) = state.approved_transfer.get_untracked() else {
                return view().into_element();
            };
            view()
                .p(px(if mobile { 16.0 } else { 28.0 }))
                .gap(px(16.0))
                .child(page_heading(
                    t!("nav.transfers").to_string(),
                    t!(
                        "request.summary",
                        count = session.request.item_count,
                        size = session
                            .request
                            .total_size
                            .map(crate::domain::send::format_size)
                            .unwrap_or_else(|| t!("files.unknown").to_string())
                    )
                    .to_string(),
                ))
                .child(
                    nsh_base::button()
                        .py(px(12.0))
                        .self_start()
                        .px(px(16.0))
                        .rounded(px(12.0))
                        .bg(theme::color(theme::SURFACE))
                        .hover(|style| style.bg(theme::color(theme::SURFACE_HOVER)))
                        .accessibility_label(t!("transfer_screen.title").to_string())
                        .on_press(move || {
                            state.transfer_details_open.set(true);
                            if mobile {
                                state
                                    .send_flow
                                    .set(Some(crate::domain::send::SendFlowStep::Transferring));
                            }
                        })
                        .child(
                            text(t!("transfer_screen.title").to_string())
                                .text_color(theme::color(theme::TEXT)),
                        ),
                )
                .into_element()
        } else if has_active.get() {
            transfer_overview(state, mobile).into_element()
        } else if state
            .recovery_sessions
            .with(|sessions| !sessions.is_empty())
        {
            recovery_sessions_panel(state, mobile)
        } else {
            empty_transfers_state(mobile)
        }
    }))
}

fn empty_transfers_state(mobile: bool) -> AnyElement {
    view()
        .test_id("transfers-empty-state")
        .w_full()
        .h_full()
        .flex_1()
        .items_center()
        .justify_center()
        .bg(theme::color(theme::BACKGROUND))
        .child(
            text(t!("transfer.none_active").to_string())
                .text_size(px(if mobile { 14.5 } else { 15.5 }))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::color(theme::MUTED)),
        )
        .into_element()
}

fn transfer_overview(state: AppState, mobile: bool) -> impl IntoElement {
    let filters = view()
        .flex_row()
        .gap_2()
        .child(transfer_filter_chip(
            state,
            TransferFilter::All,
            t!("filter.all").to_string(),
        ))
        .child(transfer_filter_chip(
            state,
            TransferFilter::Sending,
            t!("filter.sending").to_string(),
        ))
        .child(transfer_filter_chip(
            state,
            TransferFilter::Receiving,
            t!("filter.receiving").to_string(),
        ));
    let heading = page_heading(
        t!("nav.transfers").to_string(),
        t!("transfers.description").to_string(),
    );
    let list = transfer_rows(state, mobile, None);
    view()
        .flex_col()
        .gap(px(20.0))
        .p(px(if mobile { 16.0 } else { 28.0 }))
        .child(heading)
        .child(filters)
        .child(section_heading(t!("transfers.active").to_string(), None))
        .child(list)
        .child(super::super::send::desktop_transfer_card(state))
        .child(recovery_sessions_panel(state, mobile))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(icon(Icon::Shield, 15.0, theme::PRIMARY_LIGHT))
                .child(
                    text(t!("transfers.preview_note").to_string())
                        .text_size(px(10.0))
                        .text_color(theme::color(theme::MUTED)),
                ),
        )
}

fn recovery_sessions_panel(state: AppState, mobile: bool) -> AnyElement {
    dynamic(move || {
        let sessions = state.recovery_sessions.get();
        if sessions.is_empty() {
            return view().into_element();
        }
        let mut panel = view()
            .flex_col()
            .gap(px(10.0))
            .child(text(t!("transfers.recovery_title").to_string()).text_size(px(17.0)))
            .child(
                text(t!("transfers.recovery_hint").to_string())
                    .text_size(px(12.0))
                    .text_color(theme::color(theme::MUTED)),
            );
        for attempt in sessions {
            let resume_attempt = attempt.clone();
            let id = attempt.request.request_id;
            let device_name = attempt.device.name.clone();
            let count = attempt.request.item_count;
            panel = panel.child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .p(px(if mobile { 10.0 } else { 14.0 }))
                    .rounded(px(12.0))
                    .bg(theme::color(theme::SURFACE))
                    .child(
                        view()
                            .flex_col()
                            .gap(px(3.0))
                            .child(text(device_name).text_size(px(14.0)))
                            .child(
                                text(t!("transfers.item_count", count = count).to_string())
                                    .text_size(px(11.0))
                                    .text_color(theme::color(theme::MUTED)),
                            ),
                    )
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                nsh_base::button()
                                    .py(px(9.0))
                                    .self_start()
                                    .px(px(12.0))
                                    .rounded(px(10.0))
                                    .bg(theme::color(theme::LIME))
                                    .hover(|style| {
                                        style.bg(theme::color(theme::accent_hover(theme::LIME)))
                                    })
                                    .on_press(move || {
                                        state
                                            .resume_session_command
                                            .set(Some(resume_attempt.clone()))
                                    })
                                    .child(
                                        text(t!("transfers.resume").to_string())
                                            .text_color(theme::color(theme::BACKGROUND)),
                                    ),
                            )
                            .child(
                                nsh_base::button()
                                    .py(px(9.0))
                                    .self_start()
                                    .px(px(12.0))
                                    .rounded(px(10.0))
                                    .bg(theme::color(theme::SURFACE_ELEVATED))
                                    .hover(|style| style.bg(theme::color(theme::SURFACE_HOVER)))
                                    .on_press(move || {
                                        state.discard_session_command.set(Some(id));
                                        state.recovery_sessions.update(|items| {
                                            items.retain(|saved| saved.request.request_id != id)
                                        });
                                    })
                                    .child(
                                        text(t!("transfers.discard").to_string())
                                            .text_color(theme::color(theme::TEXT)),
                                    ),
                            ),
                    ),
            );
        }
        panel.into_element()
    })
    .into_element()
}

pub(super) fn history_screen(state: AppState, mobile: bool) -> impl IntoElement {
    let filters = view()
        .flex_row()
        .gap_2()
        .child(history_filter_chip(
            state,
            HistoryFilter::All,
            t!("filter.all").to_string(),
        ))
        .child(history_filter_chip(
            state,
            HistoryFilter::Sent,
            t!("filter.sent").to_string(),
        ))
        .child(history_filter_chip(
            state,
            HistoryFilter::Received,
            t!("filter.received").to_string(),
        ))
        .child(history_filter_chip(
            state,
            HistoryFilter::Failed,
            t!("filter.failed").to_string(),
        ));
    let header_actions = view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(quiet_link(t!("history.clear").to_string(), move || {
            state.dialog.set(Some(DialogKind::ClearHistory))
        }));
    super::super::components::centered_page(
        view()
            .flex_col()
            .gap(px(18.0))
            .p(px(if mobile { 16.0 } else { 28.0 }))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(page_heading(
                        t!("history.title").to_string(),
                        t!("history.description").to_string(),
                    ))
                    .when(!mobile, |view| view.child(header_actions)),
            )
            .child(search_input(state))
            .child(filters)
            .child(dynamic(move || history_rows(state, mobile))),
    )
}
