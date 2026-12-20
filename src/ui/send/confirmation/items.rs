use nsh_core::{element::virtual_list, prelude::*};
use rust_i18n::t;

use crate::{
    app::AppState,
    domain::send::{
        ContentType, MetadataState, PayloadKind, PayloadSource, SelectedItem, SendDraft,
        SendFlowStep,
    },
    ui::{
        icons::{Icon, icon},
        theme::{self, color, send_confirmation as tokens},
    },
};

use super::{
    super::{choose_paths, components, remove_item},
    controls,
};

pub fn list_height(count: usize) -> f32 {
    if count == 0 {
        56.0
    } else {
        count.min(tokens::VISIBLE_FILES) as f32 * tokens::ROW_HEIGHT + 8.0
    }
}

pub fn section(state: AppState) -> impl IntoElement {
    let count = computed(move || state.send_draft.with(|draft| draft.items.len()));
    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .child(
            view().h(px(22.0)).flex_row().items_center().gap_2().child(
                text(move || {
                    let locale = state.language.get().code();
                    state
                        .send_draft
                        .with(|draft| super::super::summary::draft_summary(draft, locale))
                })
                .flex_1()
                .min_w(px(0.0))
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .tooltip(
                    text(move || {
                        let locale = state.language.get().code();
                        state
                            .send_draft
                            .with(|draft| super::super::summary::draft_summary(draft, locale))
                    })
                    .text_size(px(12.0))
                    .p(px(6.0))
                    .bg(color(tokens::GROUP)),
                )
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(tokens::TEXT)),
            ),
        )
        .child(dynamic(move || {
            let count = count.get();
            let height = viewport_height(state, count);
            let overflowing = count as f32 * tokens::ROW_HEIGHT > height;
            let list = if count == 0 {
                view()
                    .h(px(48.0))
                    .items_center()
                    .justify_center()
                    .child(
                        text(t!("send.no_items_yet").to_string())
                            .text_size(px(12.0))
                            .text_color(color(tokens::SECONDARY)),
                    )
                    .into_element()
            } else if !overflowing {
                // A short list has no scroll container, wheel capture or scrollbar.
                view()
                    .flex_col()
                    .children((0..count).map(move |index| row_at(state, index)))
                    .into_element()
            } else {
                virtual_list(count, move |position| {
                    dynamic(move || {
                        let index = position.index();
                        state.send_draft.with(|draft| {
                            draft
                                .items
                                .get(index)
                                .cloned()
                                .map(|item| row(state, item))
                                .unwrap_or_else(|| view().into_element())
                        })
                    })
                })
                .test_id("send-files-scroll")
                .keys(move || {
                    state
                        .send_draft
                        .with(|draft| draft.items.iter().map(|item| item.id.0).collect::<Vec<_>>())
                })
                .h(px(height))
                .estimated_item_size(px(tokens::ROW_HEIGHT))
                .into_element()
            };
            view()
                .mt(px(6.0))
                .p(px(4.0))
                .flex_shrink_0()
                .h(px(height + 8.0))
                .rounded(px(24.0))
                .bg(color(tokens::GROUP))
                .overflow_hidden()
                .child(list)
        }))
        .child(
            controls::neon_green(
                t!("send.add_more_files").to_string(),
                Some(Icon::Plus),
                move || {
                    // Text drafts can append real files without erasing the text.
                    let kind = state.send_draft.with_untracked(|draft| draft.content_type);
                    let kind = if kind == ContentType::Text {
                        ContentType::Files
                    } else {
                        kind
                    };
                    choose_paths(state, kind, SendFlowStep::RecipientSelection);
                },
            )
            .test_id("send-add-more")
            .self_start()
            .flex_shrink_0()
            .mt(px(6.0))
            .disabled(move || {
                state.send_busy.get()
                    || state.picker_open.get()
                    || state
                        .request_state
                        .with(crate::domain::request::RequestState::blocks_submission)
            }),
        )
}

fn viewport_height(state: AppState, count: usize) -> f32 {
    let peers = super::devices::list_height(state);
    let disconnected = if state
        .send_draft
        .with(|draft| draft.selected_device.is_some())
        && !state.recipient_available()
    {
        28.0
    } else {
        0.0
    };
    let available =
        (nsh_core::element::window().height.0 - 36.0 - 251.0 - peers - disconnected - 8.0)
            .max(tokens::ROW_HEIGHT);
    (list_height(count) - 8.0).min(available)
}

fn row_at(state: AppState, index: usize) -> AnyElement {
    let id = state
        .send_draft
        .with_untracked(|draft| draft.items.get(index).map(|item| item.id));
    dynamic(move || {
        let item = state
            .send_draft
            .with(|draft| draft.items.iter().find(|item| Some(item.id) == id).cloned());
        item.map(|item| row(state, item))
            .unwrap_or_else(|| view().into_element())
    })
    .into_element()
}

fn row(state: AppState, item: SelectedItem) -> AnyElement {
    let name = if matches!(item.source, PayloadSource::Text(_)) {
        t!("send.text_message").to_string()
    } else {
        item.display_name.clone()
    };
    let tooltip = match &item.source {
        PayloadSource::Text(value) => value.chars().take(240).collect::<String>(),
        _ => name.clone(),
    };
    let size = components::item_size(&item);
    let failed = matches!(item.metadata_state, MetadataState::Failed(_));
    let id = item.id;
    view()
        .test_id(&format!("selected-item-{}", id.0))
        .h(px(tokens::ROW_HEIGHT))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .px(px(7.0))
        .child(file_icon(item.kind))
        .child(
            text(name)
                .flex_1()
                .min_w(px(0.0))
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .tooltip(
                    text(tooltip)
                        .text_size(px(12.0))
                        .p(px(6.0))
                        .bg(color(tokens::GROUP)),
                )
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(color(tokens::TEXT)),
        )
        .child(
            text(size.clone())
                .w(px(76.0))
                .flex_shrink_0()
                .number_of_lines(1)
                .text_right()
                .tooltip(
                    text(size)
                        .text_size(px(12.0))
                        .p(px(6.0))
                        .bg(color(tokens::GROUP)),
                )
                .text_size(px(12.0))
                .text_color(color(if failed {
                    crate::ui::theme::WARNING
                } else {
                    tokens::SIZE_TEXT
                })),
        )
        .child(
            controls::icon_button(Icon::Close, t!("send.remove_item").to_string(), move || {
                remove_item(state, id)
            })
            .test_id(&format!("remove-selected-item-{}", id.0))
            .disabled(move || {
                state
                    .request_state
                    .with(crate::domain::request::RequestState::blocks_submission)
            })
            .hover(|style| style.bg(color(tokens::REMOVE_HOVER))),
        )
        .into_element()
}

fn file_icon(kind: PayloadKind) -> impl IntoElement {
    let glyph = match kind {
        PayloadKind::Video => Icon::Video,
        PayloadKind::Archive => Icon::Archive,
        PayloadKind::Image => Icon::Image,
        PayloadKind::Directory => Icon::Folder,
        PayloadKind::Document => Icon::FileText,
        PayloadKind::Audio => Icon::Audio,
        PayloadKind::Text => Icon::FileText,
        PayloadKind::File | PayloadKind::Unknown => Icon::File,
    };
    view()
        .size(px(28.0))
        .flex_shrink_0()
        .rounded(px(10.0))
        .items_center()
        .justify_center()
        .bg(color(tokens::GROUP))
        .child(icon(glyph, 17.0, theme::ORANGE))
}

pub(super) fn send_label(_draft: &SendDraft, locale: &str) -> String {
    t!("send.send", locale = locale).to_string()
}
