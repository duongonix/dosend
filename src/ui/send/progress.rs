use nsh_core::{element::virtual_list, prelude::*};
use rust_i18n::t;

use crate::{
    app::AppState,
    domain::send::{PayloadKind, SelectedItem, TransferSession, TransferStatus},
    ui::{
        icons::{Icon, icon},
        theme,
    },
};

use super::{cancel_transfer, components, finish_mobile_flow, toggle_transfer};

pub fn desktop_transfer_card(state: AppState) -> AnyElement {
    dynamic(move || {
        if state.transfer_filter.get() == crate::app::TransferFilter::Receiving {
            return view().hidden().into_element();
        }
        match state.active_transfer.get() {
            Some(session) => desktop_card(state, session),
            None => view().hidden().into_element(),
        }
    })
    .into_element()
}

pub fn mobile_screen(state: AppState) -> AnyElement {
    let session = state.active_transfer.get();
    match session {
        Some(session) => mobile_session(state, session).into_element(),
        None => components::mobile_page(
            view()
                .flex_1()
                .items_center()
                .justify_center()
                .child(text(t!("transfer.none_active").to_string())),
        )
        .into_element(),
    }
}

fn desktop_card(state: AppState, session: TransferSession) -> AnyElement {
    let current = session.draft.items.get(session.current_index).cloned();
    let percent = display_percent(&session);
    let label = match session.status {
        TransferStatus::Paused => t!("progress.paused_simulated").to_string(),
        TransferStatus::Transferring => t!(
            "progress.sending_to_simulated",
            recipient = recipient_name(state, &session)
        )
        .to_string(),
        TransferStatus::Completed => t!("progress.completed_simulated").to_string(),
        TransferStatus::Cancelled => t!("progress.cancelled_simulated").to_string(),
    };
    view()
        .flex_col()
        .gap(px(9.0))
        .p(px(16.0))
        .rounded(px(24.0))
        .bg(theme::color(theme::SURFACE))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(current.as_ref().map_or_else(
                    || components::file_icon(PayloadKind::File, 38.0),
                    |item| components::file_icon(item.kind, 38.0),
                ))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap_1()
                        .child(
                            text(current.as_ref().map_or_else(
                                || t!("progress.transfer").to_string(),
                                |item| item.display_name.clone(),
                            ))
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::color(theme::TEXT)),
                        )
                        .child(
                            text(label)
                                .text_size(px(11.0))
                                .text_color(theme::color(theme::SECONDARY)),
                        ),
                )
                .child(
                    text(format!("{percent}%"))
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(theme::TEXT)),
                )
                .child(transfer_controls(state, session.status)),
        )
        .child(progress_bar(percent))
        .child(
            text(current.as_ref().map_or_else(
                || t!("progress.all_items_processed").to_string(),
                |item| {
                    t!(
                        "progress.item_of",
                        size = components::item_size(item),
                        current = session.current_index + 1,
                        total = session.draft.items.len()
                    )
                    .to_string()
                },
            ))
            .text_size(px(10.5))
            .text_color(theme::color(theme::SECONDARY)),
        )
        .into_element()
}

fn mobile_session(state: AppState, session: TransferSession) -> impl IntoElement {
    let current = session.draft.items.get(session.current_index).cloned();
    let terminal = matches!(
        session.status,
        TransferStatus::Completed | TransferStatus::Cancelled
    );
    let heading = match session.status {
        TransferStatus::Completed => t!("progress.complete_title"),
        TransferStatus::Cancelled => t!("progress.cancelled_title"),
        _ => t!("progress.sending_files"),
    };
    let recipient = recipient_name(state, &session);
    let total = components::draft_size(&session.draft);
    let count = session.draft.items.len();

    components::mobile_page(
        view()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .child(components::flow_header(
                heading,
                move || finish_mobile_flow(state),
                move || finish_mobile_flow(state),
            ))
            .child(
                scroll().flex_1().min_h(px(0.0)).px(px(16.0)).child(
                    view()
                        .flex_col()
                        .items_center()
                        .gap(px(14.0))
                        .pt(px(18.0))
                        .pb(px(18.0))
                        .child(
                            view()
                                .size(px(76.0))
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .bg(theme::color(theme::LIME))
                                .child(icon(Icon::Send, 34.0, theme::DARK)),
                        )
                        .child(
                            text(t!("progress.sending_to", recipient = recipient).to_string())
                                .text_size(px(19.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme::color(theme::TEXT)),
                        )
                        .child(
                            text(
                                t!("progress.files_total", count = count, total = total)
                                    .to_string(),
                            )
                            .text_size(px(12.0))
                            .text_color(theme::color(theme::SECONDARY)),
                        )
                        .child(current_transfer_card(&session, current.as_ref()))
                        .child(queue_section(&session))
                        .child(
                            text(t!("progress.simulation_notice").to_string())
                                .text_size(px(10.5))
                                .text_color(theme::color(theme::MUTED)),
                        ),
                ),
            )
            .child(if terminal {
                view()
                    .w_full()
                    .flex_row()
                    .justify_end()
                    .px(px(16.0))
                    .pb(px(14.0))
                    .child(components::primary_button(
                        t!("common.done").to_string(),
                        true,
                        move || finish_mobile_flow(state),
                    ))
                    .into_element()
            } else {
                view()
                    .flex_row()
                    .gap(px(10.0))
                    .px(px(16.0))
                    .pb(px(14.0))
                    .child(crate::ui::components::transfer_actions(
                        session.status == TransferStatus::Paused,
                        false,
                        move || toggle_transfer(state),
                        move || super::cancel_transfer(state),
                    ))
                    .into_element()
            }),
    )
}

fn current_transfer_card(
    session: &TransferSession,
    current: Option<&SelectedItem>,
) -> impl IntoElement {
    let percent = display_percent(session);
    let title = match session.status {
        TransferStatus::Paused => t!("progress.paused").to_string(),
        TransferStatus::Completed => t!("progress.completed").to_string(),
        TransferStatus::Cancelled => t!("progress.cancelled").to_string(),
        TransferStatus::Transferring => t!("progress.sending").to_string(),
    };
    view()
        .w_full()
        .gap(px(12.0))
        .p(px(16.0))
        .rounded(px(24.0))
        .bg(theme::color(theme::SURFACE))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(current.map_or_else(
                    || components::file_icon(PayloadKind::File, 42.0),
                    |item| components::file_icon(item.kind, 42.0),
                ))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(3.0))
                        .child(
                            text(current.map_or_else(
                                || title.to_owned(),
                                |item| item.display_name.clone(),
                            ))
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::color(theme::TEXT)),
                        )
                        .child(
                            text(current.map_or_else(
                                || t!("progress.all_items_processed").to_string(),
                                |_| {
                                    t!(
                                        "progress.file_of",
                                        current = session.current_index + 1,
                                        total = session.draft.items.len()
                                    )
                                    .to_string()
                                },
                            ))
                            .text_size(px(10.5))
                            .text_color(theme::color(theme::SECONDARY)),
                        ),
                )
                .child(
                    text(format!("{percent}%"))
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(theme::TEXT)),
                ),
        )
        .child(progress_bar(percent))
        .child(
            text(current.map_or_else(
                || "".to_owned(),
                |item| match item.size_bytes {
                    Some(size) => {
                        let moved = ((size as u128 * percent as u128) / 100) as u64;
                        t!(
                            "progress.size_simulated",
                            moved = crate::domain::send::format_size(moved),
                            total = crate::domain::send::format_size(size)
                        )
                        .to_string()
                    }
                    None => t!("progress.size_unavailable_simulated").to_string(),
                },
            ))
            .text_size(px(10.5))
            .text_color(theme::color(theme::SECONDARY)),
        )
}

fn queue_section(session: &TransferSession) -> AnyElement {
    let start = session
        .current_index
        .saturating_add(1)
        .min(session.draft.items.len());
    let queue = session.draft.items[start..].to_vec();
    view()
        .w_full()
        .items_start()
        .gap(px(8.0))
        .child(
            text(t!("progress.queue_count", count = queue.len()).to_string())
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::color(theme::TEXT)),
        )
        .child(if queue.is_empty() {
            text(t!("progress.no_remaining_items").to_string())
                .text_size(px(11.0))
                .text_color(theme::color(theme::MUTED))
                .into_element()
        } else {
            virtual_list(queue.len(), move |position| {
                queue
                    .get(position.index())
                    .cloned()
                    .map(|item| queue_row(item).into_element())
                    .unwrap_or_else(|| view().into_element())
            })
            .estimated_item_size(px(52.0))
            .row_gap(px(5.0))
            .h(px(178.0))
            .into_element()
        })
        .into_element()
}

fn queue_row(item: SelectedItem) -> impl IntoElement {
    view()
        .h(px(52.0))
        .flex_row()
        .items_center()
        .gap_3()
        .px(px(9.0))
        .rounded(px(11.0))
        .bg(theme::color(theme::SURFACE))
        .child(components::file_icon(item.kind, 34.0))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(2.0))
                .child(
                    text(item.display_name.clone())
                        .text_size(px(11.5))
                        .text_color(theme::color(theme::TEXT)),
                )
                .child(
                    text(
                        t!("progress.pending_item", size = components::item_size(&item))
                            .to_string(),
                    )
                    .text_size(px(10.0))
                    .text_color(theme::color(theme::SECONDARY)),
                ),
        )
        .child(icon(Icon::Circle, 17.0, theme::MUTED))
}

fn progress_bar(progress: u8) -> impl IntoElement {
    view()
        .relative()
        .w_full()
        .h(px(9.0))
        .rounded_full()
        .bg(theme::color(theme::PROGRESS_TRACK))
        .overflow_hidden()
        .child(
            view()
                .relative()
                .w(relative(progress as f32 / 100.0))
                .h_full()
                .rounded_full()
                .overflow_hidden()
                .bg(theme::color(theme::LIME)),
        )
}

fn transfer_controls(state: AppState, status: TransferStatus) -> impl IntoElement {
    match status {
        TransferStatus::Transferring | TransferStatus::Paused => {
            crate::ui::components::transfer_actions(
                status == TransferStatus::Paused,
                true,
                move || toggle_transfer(state),
                move || cancel_transfer(state),
            )
            .into_element()
        }
        _ => view().hidden().into_element(),
    }
}

fn recipient_name(state: AppState, session: &TransferSession) -> String {
    let selected_id = session.draft.selected_device;
    state
        .discovery
        .with(|snapshot| {
            snapshot
                .devices
                .iter()
                .find(|device| Some(device.id) == selected_id)
                .map(|device| device.name.clone())
        })
        .unwrap_or_else(|| t!("common.unknown_device").to_string())
}

fn display_percent(session: &TransferSession) -> u8 {
    if session.status == TransferStatus::Completed {
        100
    } else {
        session.progress_percent
    }
}
