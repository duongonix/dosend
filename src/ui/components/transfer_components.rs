use crate::{
    app::{AppState, DialogKind, HistoryFilter, TransferFilter},
    domain::{FileKind, Transfer, TransferDirection},
    fixtures,
};
use nsh_base::{button, progress, switch};
use nsh_core::{element::input, prelude::*};
use rust_i18n::t;

use super::super::{
    icons::{Icon, icon},
    theme,
};
use super::transfer_actions;
pub fn transfer_card(state: AppState, transfer: Transfer, mobile: bool) -> AnyElement {
    if mobile {
        return transfer_card_mobile(state, transfer).into_element();
    }
    let paused = state.paused_transfer;
    let paused_status = move || paused.get() == Some(transfer.id);
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .px(px(14.0))
        .py(px(12.0))
        .min_h(px(72.0))
        .border_color(theme::color(theme::BORDER_SUBTLE))
        .child(file_icon(transfer.kind, 42.0))
        .child(
            view()
                .w(px(245.0))
                .min_w(px(0.0))
                .gap_1()
                .child(
                    text(transfer.filename)
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(theme::TEXT)),
                )
                .child(
                    text(format!(
                        "{} · {}",
                        transfer.size,
                        transfer
                            .group_count
                            .map(|count| t!("transfer.file_count", count = count).to_string())
                            .unwrap_or_default()
                    ))
                    .text_size(px(11.0))
                    .text_color(theme::color(theme::SECONDARY)),
                ),
        )
        .child(
            view()
                .w(px(170.0))
                .gap_2()
                .child(
                    text(move || {
                        if paused_status() {
                            t!("transfer.paused").to_string()
                        } else {
                            match transfer.direction {
                                TransferDirection::Sending => {
                                    t!("transfer.sending_to", peer = transfer.peer).to_string()
                                }
                                TransferDirection::Receiving => {
                                    t!("transfer.receiving_from", peer = transfer.peer).to_string()
                                }
                            }
                        }
                    })
                    .text_size(px(11.0))
                    .text_color(theme::color(theme::SECONDARY)),
                )
                .child(progress_bar(transfer.progress, 6.0)),
        )
        .child(
            view()
                .w(px(120.0))
                .items_end()
                .gap_1()
                .child(
                    text(transfer.speed)
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(theme::TEXT)),
                )
                .child(
                    text(
                        t!(
                            "transfer.progress_remaining",
                            percent = transfer.progress,
                            remaining = t!(
                                "transfer.remaining_seconds",
                                seconds = transfer.remaining_seconds
                            )
                        )
                        .to_string(),
                    )
                    .text_size(px(10.0))
                    .text_color(theme::color(theme::SECONDARY)),
                ),
        )
        .child(transfer_controls(state, transfer.id))
        .into_element()
}

fn transfer_card_mobile(state: AppState, transfer: Transfer) -> impl IntoElement {
    let paused = state.paused_transfer;
    view()
        .gap_2()
        .p(px(14.0))
        .rounded(px(24.0))
        .bg(theme::color(theme::SURFACE))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(file_icon(transfer.kind, 40.0))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap_1()
                        .child(
                            text(transfer.filename)
                                .text_size(px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::color(theme::TEXT)),
                        )
                        .child(
                            text(format!(
                                "{} {}",
                                match transfer.direction {
                                    TransferDirection::Sending => t!("transfer.sending_to_short"),
                                    TransferDirection::Receiving =>
                                        t!("transfer.receiving_from_short"),
                                },
                                transfer.peer
                            ))
                            .text_size(px(11.0))
                            .text_color(theme::color(theme::SECONDARY)),
                        ),
                )
                .child(
                    text(format!("{}%", transfer.progress))
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(theme::TEXT)),
                ),
        )
        .child(progress_bar(transfer.progress, 6.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(move || {
                        if paused.get() == Some(transfer.id) {
                            t!("transfer.paused").to_string()
                        } else {
                            t!(
                                "transfer.speed_remaining",
                                speed = transfer.speed,
                                remaining = t!(
                                    "transfer.remaining_seconds",
                                    seconds = transfer.remaining_seconds
                                )
                            )
                            .to_string()
                        }
                    })
                    .text_size(px(11.0))
                    .text_color(theme::color(theme::SECONDARY)),
                )
                .child(transfer_controls(state, transfer.id)),
        )
}

fn progress_bar(percent: u8, height: f32) -> impl IntoElement {
    progress()
        .value(percent as f32)
        .accessibility_label(Some(SharedString::from(
            t!("progress.transfer").to_string(),
        )))
        .w_full()
        .track_style(move |style| {
            style
                .h(px(height))
                .rounded_full()
                .overflow_hidden()
                .bg(theme::color(theme::PROGRESS_TRACK))
        })
        .indicator_style(|style| {
            style
                .h_full()
                .rounded_full()
                .bg(theme::color(theme::PRIMARY))
        })
}

fn transfer_controls(state: AppState, id: u8) -> impl IntoElement {
    let paused = state.paused_transfer;
    dynamic(move || {
        let is_paused = paused.get() == Some(id);
        transfer_actions(
            is_paused,
            true,
            move || {
                paused.update(|current| {
                    *current = if *current == Some(id) { None } else { Some(id) }
                });
            },
            move || state.dialog.set(Some(DialogKind::CancelTransfer(id))),
        )
    })
}

pub fn file_icon(kind: FileKind, size: f32) -> impl IntoElement {
    let glyph = match kind {
        FileKind::Archive => Icon::Archive,
        FileKind::Image => Icon::Image,
        FileKind::Pdf => Icon::FileText,
        FileKind::Document => Icon::FileText,
        FileKind::Video => Icon::Video,
    };
    view()
        .size(px(size))
        .items_center()
        .justify_center()
        .rounded(px(14.0))
        .bg(theme::color(theme::SURFACE_HOVER))
        .child(icon(glyph, size * 0.52, theme::ORANGE))
}

pub fn filter_chip(
    label: impl Into<String>,
    selected: bool,
    action: impl Fn() + 'static,
) -> impl IntoElement {
    let label = label.into();
    button()
        .px(px(12.0))
        .py(px(7.0))
        .rounded_full()
        .bg(theme::color(if selected {
            theme::SURFACE_SELECTED
        } else {
            theme::SURFACE
        }))
        .hover(|s| {
            s.bg(theme::color(if selected {
                theme::accent_hover(theme::SURFACE_SELECTED)
            } else {
                theme::SURFACE_HOVER
            }))
        })
        .active(|s| s.opacity(0.85))
        .selected(selected)
        .accessibility_label(label.clone())
        .on_press(action)
        .child(
            text(label)
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::color(if selected {
                    theme::DARK
                } else {
                    theme::SECONDARY
                })),
        )
}

pub fn search_input(state: AppState) -> impl IntoElement {
    let query = state.history_query;
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .h(px(42.0))
        .px(px(12.0))
        .rounded(px(20.0))
        .bg(theme::color(theme::INPUT))
        .child(icon(Icon::Search, 17.0, theme::MUTED))
        .child(
            input()
                .flex_1()
                .h_full()
                .value(move || query.get())
                .placeholder(t!("history.search").to_string())
                .placeholder_color(rgb(theme::SECONDARY))
                .text_color(theme::color(theme::TEXT))
                .caret_color(rgb(theme::PRIMARY))
                .on_change(move |value: &str| query.set(value.to_owned())),
        )
}

pub fn settings_toggle(
    label: impl Into<String>,
    description: impl Into<String>,
    value: Signal<bool>,
) -> impl IntoElement {
    settings_toggle_with_action(
        label,
        description,
        move || value.get(),
        move |checked| value.set(checked),
    )
}

pub fn settings_toggle_with_action(
    label: impl Into<String>,
    description: impl Into<String>,
    checked: impl Fn() -> bool + 'static,
    action: impl Fn(bool) + 'static,
) -> AnyElement {
    let label = label.into();
    let description = description.into();
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .px(px(16.0))
        .py(px(14.0))
        .border_color(theme::color(theme::BORDER_SUBTLE))
        .child(
            view()
                .flex_1()
                .gap_1()
                .child(
                    text(label.clone())
                        .text_size(px(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::color(theme::TEXT)),
                )
                .child(
                    text(description)
                        .text_size(px(11.0))
                        .text_color(theme::color(theme::SECONDARY)),
                ),
        )
        .child(
            switch()
                .checked(checked)
                .accessibility_label(label)
                .hit_slop(EdgeInsets::all(px(8.0)))
                .track_class("h-6 w-11 rounded-full bg-[#333333] checked:bg-[#3035F5]")
                .thumb_class(
                    "m-[3px] size-[18px] rounded-full bg-[#F5F5EF] checked:translate-x-[18px]",
                )
                .on_change(move |checked: &bool| action(*checked)),
        )
        .into_element()
}

fn accent_for_state_icon(kind: Icon) -> u32 {
    match kind {
        Icon::Desktop => theme::ORANGE,
        Icon::History => theme::LAVENDER,
        Icon::Qr => theme::LAVENDER,
        Icon::Download => theme::PINK,
        _ => theme::LIME,
    }
}

pub fn empty_state(
    title: impl Into<String>,
    description: impl Into<String>,
    kind: Icon,
) -> impl IntoElement {
    let title = title.into();
    let description = description.into();
    view()
        .w_full()
        .items_center()
        .justify_center()
        .gap_3()
        .p(px(30.0))
        .rounded(px(24.0))
        .bg(theme::color(theme::SURFACE))
        .child(
            view()
                .size(px(64.0))
                .items_center()
                .justify_center()
                .rounded(px(22.0))
                .bg(theme::color(accent_for_state_icon(kind)))
                .child(icon(
                    kind,
                    28.0,
                    theme::accent_foreground(accent_for_state_icon(kind)),
                )),
        )
        .child(
            text(title)
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::color(theme::TEXT)),
        )
        .child(
            text(description)
                .text_size(px(11.0))
                .text_color(theme::color(theme::SECONDARY)),
        )
}

pub fn transfer_filter_chip(
    state: AppState,
    filter: TransferFilter,
    label: impl Into<String>,
) -> impl IntoElement {
    filter_chip(label, state.transfer_filter.get() == filter, move || {
        state.transfer_filter.set(filter)
    })
}

pub fn history_filter_chip(
    state: AppState,
    filter: HistoryFilter,
    label: impl Into<String>,
) -> impl IntoElement {
    filter_chip(label, state.history_filter.get() == filter, move || {
        state.history_filter.set(filter)
    })
}

pub fn transfer_rows(state: AppState, mobile: bool, limit: Option<usize>) -> impl IntoElement {
    let filter = state.transfer_filter.get();
    let cancelled = state.cancelled_transfers.get();
    let rows = fixtures::TRANSFERS
        .iter()
        .copied()
        .filter(|transfer| !cancelled.contains(&transfer.id))
        .filter(|transfer| match filter {
            TransferFilter::All => true,
            TransferFilter::Sending => transfer.direction == TransferDirection::Sending,
            TransferFilter::Receiving => transfer.direction == TransferDirection::Receiving,
        })
        .take(limit.unwrap_or(usize::MAX))
        .collect::<Vec<_>>();
    if rows.is_empty() {
        return empty_state(
            t!("transfers.empty_title").to_string(),
            t!("transfers.empty_hint").to_string(),
            Icon::Send,
        )
        .into_element();
    }
    let mut content = view().rounded(px(24.0)).bg(theme::color(theme::SURFACE));
    for transfer in rows.iter().copied() {
        content = content.child(transfer_card(state, transfer, mobile));
    }
    content.into_element()
}
