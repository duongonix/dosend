use crate::{
    app::{AppState, HistoryFilter},
    domain::{HistoryRecord, TransferDirection, TransferResult, send::format_size},
    ui::{
        icons::{Icon, icon},
        theme,
    },
};
use chrono::{Local, TimeZone};
use nsh_core::prelude::*;
use rust_i18n::t;

pub fn history_rows(state: AppState, mobile: bool) -> AnyElement {
    let query = state.history_query.get().to_lowercase();
    let filter = state.history_filter.get();
    let rows = state
        .history
        .get()
        .into_iter()
        .filter(|row| match filter {
            HistoryFilter::All => true,
            HistoryFilter::Sent => row.direction == TransferDirection::Sending,
            HistoryFilter::Received => row.direction == TransferDirection::Receiving,
            HistoryFilter::Failed => matches!(
                row.result,
                TransferResult::Failed | TransferResult::Cancelled
            ),
        })
        .filter(|row| {
            query.is_empty()
                || row.filename.to_lowercase().contains(&query)
                || row.peer.to_lowercase().contains(&query)
        })
        .collect::<Vec<_>>();
    if rows.is_empty() {
        return crate::ui::components::empty_state(
            t!("history.no_match").to_string(),
            t!("history.no_match_hint").to_string(),
            Icon::History,
        )
        .into_element();
    }
    view()
        .rounded(px(24.0))
        .bg(theme::color(theme::SURFACE))
        .children(rows.into_iter().map(|row| recent_transfer_row(row, mobile)))
        .into_element()
}

pub fn recent_transfer_row(transfer: HistoryRecord, mobile: bool) -> AnyElement {
    let (status_icon, status_color, status_label) = match transfer.result {
        TransferResult::Completed => (
            Icon::CheckCircle,
            theme::SUCCESS,
            t!("history.completed").to_string(),
        ),
        TransferResult::Failed => (Icon::Close, theme::ERROR, t!("history.failed").to_string()),
        TransferResult::Cancelled => (
            Icon::Close,
            theme::WARNING,
            t!("history.cancelled").to_string(),
        ),
    };
    let direction = match transfer.direction {
        TransferDirection::Sending => t!("history.sent_to", peer = transfer.peer).to_string(),
        TransferDirection::Receiving => {
            t!("history.received_from", peer = transfer.peer).to_string()
        }
    };
    let detail = if transfer.result == TransferResult::Failed {
        format!("{direction} · {}", t!("history.disconnected"))
    } else {
        direction
    };
    let size = transfer
        .size_bytes
        .map(format_size)
        .unwrap_or_else(|| t!("files.unknown").to_string());
    let time = Local
        .timestamp_millis_opt(transfer.timestamp_ms)
        .single()
        .map(|date| {
            t!(
                "history.date_at",
                date = date
                    .format(if mobile { "%m-%d" } else { "%Y-%m-%d" })
                    .to_string(),
                time = date.format("%H:%M").to_string()
            )
            .to_string()
        })
        .unwrap_or_else(|| t!("files.unknown").to_string());
    let kind = transfer.kind;
    view()
        .flex_row()
        .items_center()
        .gap(px(if mobile { 8.0 } else { 12.0 }))
        .px(px(if mobile { 10.0 } else { 14.0 }))
        .py(px(11.0))
        .child(crate::ui::components::file_icon(
            kind,
            if mobile { 34.0 } else { 38.0 },
        ))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap_1()
                .child(
                    text(transfer.filename)
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                        .text_size(px(if mobile { 11.0 } else { 12.0 }))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(theme::TEXT)),
                )
                .child(
                    text(format!("{size} · {detail}"))
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                        .text_size(px(10.0))
                        .text_color(theme::color(theme::SECONDARY)),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(if mobile { 4.0 } else { 8.0 }))
                .child(
                    text(time)
                        .number_of_lines(1)
                        .text_size(px(if mobile { 9.0 } else { 11.0 }))
                        .text_color(theme::color(theme::SECONDARY)),
                )
                .child(icon(status_icon, 15.0, status_color))
                .child(
                    text(status_label)
                        .number_of_lines(1)
                        .text_size(px(if mobile { 9.0 } else { 10.0 }))
                        .text_color(theme::color(status_color)),
                ),
        )
        .into_element()
}
