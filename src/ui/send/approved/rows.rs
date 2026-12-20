use crate::{
    domain::{request::RequestItem, send::format_size},
    ui::{
        icons::{Icon, icon},
        theme,
    },
};
use nsh_core::{element::virtual_list, prelude::*};
use rust_i18n::t;

pub fn list(
    state: crate::app::AppState,
    items: Vec<RequestItem>,
    total_size: Option<u64>,
    receiving: bool,
    mobile: bool,
) -> AnyElement {
    let items = std::sync::Arc::new(items);
    let count = items.len();
    let keys = items.iter().map(|item| item.id).collect::<Vec<_>>();
    view()
        .test_id("transfer-file-list")
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .rounded(px(20.0))
        .overflow_hidden()
        .bg(theme::color(theme::FILE_LIST))
        .child(
            view()
                .h(px(if mobile { 40.0 } else { 44.0 }))
                .flex_shrink_0()
                .flex_row()
                .items_center()
                .justify_between()
                .px(px(if mobile { 13.0 } else { 17.0 }))
                .child(
                    text(
                        t!("transfer_screen.files", count = count)
                            .to_string()
                            .to_uppercase(),
                    )
                    .number_of_lines(1)
                    .text_size(px(if mobile { 13.0 } else { 15.0 }))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::color(theme::TEXT)),
                )
                .child(dynamic(move || {
                    let bytes = state.approved_transfer.with(|session| {
                        session
                            .as_ref()
                            .map(|session| session.progress.bytes())
                            .unwrap_or_default()
                    });
                    let total = total_size
                        .map(format_size)
                        .unwrap_or_else(|| t!("files.unknown").to_string());
                    text(format!("{} / {total}", format_size(bytes)))
                        .number_of_lines(1)
                        .text_size(px(if mobile { 11.0 } else { 13.0 }))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::color(theme::SECONDARY))
                })),
        )
        .child(
            virtual_list(count, move |position| {
                let items = items.clone();
                dynamic(move || {
                    items
                        .get(position.index())
                        .map(|item| {
                            let progress = state
                                .approved_transfer
                                .with(|session| {
                                    session
                                        .as_ref()
                                        .and_then(|session| session.progress.files.get(&item.id))
                                        .cloned()
                                })
                                .unwrap_or_default();
                            row(item, &progress, receiving, mobile)
                        })
                        .unwrap_or_else(|| view().into_element())
                })
            })
            .keys(move || keys.clone())
            .estimated_item_size(px(if mobile { 60.0 } else { 52.0 }))
            .flex_1()
            .min_h(px(0.0)),
        )
        .into_element()
}

fn row(
    item: &RequestItem,
    progress: &crate::domain::transfer::FileProgress,
    receiving: bool,
    mobile: bool,
) -> AnyElement {
    use crate::domain::transfer::{Status, percent};
    let glyph = match item.kind.as_str() {
        "video" => Icon::Video,
        "image" => Icon::Image,
        "archive" => Icon::Archive,
        "directory" => Icon::Folder,
        "audio" => Icon::Audio,
        "document" | "text" => Icon::FileText,
        _ => Icon::File,
    };
    let name = if item.kind == "text" {
        t!("send.text_message").to_string()
    } else {
        item.name.clone()
    };
    let size = item
        .size_bytes
        .map(format_size)
        .unwrap_or_else(|| t!("files.unknown").to_string());
    let fraction = percent(
        progress.bytes,
        item.size_bytes,
        progress.status == Status::Completed,
    );
    let indicator = if progress.status == Status::Completed {
        t!("transfer_screen.completed").to_string()
    } else if progress.status == Status::Transferring {
        fraction
            .map(|value| format!("{value}%"))
            .unwrap_or_else(|| t!("transfer_screen.transferring").to_string())
    } else {
        t!(progress.status.key()).to_string()
    };
    let bar = progress_bar(fraction, receiving, mobile);
    let label = view()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .gap(px(2.0))
        .child(
            text(name)
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .text_size(px(if mobile { 12.0 } else { 13.0 }))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::color(theme::TEXT)),
        )
        .child(
            text(size)
                .number_of_lines(1)
                .text_size(px(if mobile { 10.0 } else { 11.0 }))
                .text_color(theme::color(theme::SECONDARY)),
        );
    let progress_view = view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .flex_1()
        .min_w(px(if mobile { 54.0 } else { 100.0 }))
        .child(bar)
        .child(
            text(indicator)
                .w(px(if mobile { 34.0 } else { 64.0 }))
                .text_right()
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .text_size(px(if mobile { 10.0 } else { 11.0 }))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::color(theme::SECONDARY)),
        );
    let right = if progress.status == Status::Completed {
        view()
            .size(px(if mobile { 25.0 } else { 28.0 }))
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(theme::color(theme::LIME))
            .child(icon(Icon::Check, 16.0, theme::DARK))
            .into_element()
    } else {
        progress_view.into_element()
    };

    view()
        .test_id(&format!("transfer-file-{}", item.id))
        .h(px(if mobile { 60.0 } else { 52.0 }))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .gap(px(if mobile { 8.0 } else { 12.0 }))
        .px(px(if mobile { 10.0 } else { 14.0 }))
        .bg(theme::color(theme::FILE_ROW))
        .child(
            view()
                .size(px(if mobile { 33.0 } else { 36.0 }))
                .flex_shrink_0()
                .rounded(px(9.0))
                .items_center()
                .justify_center()
                .bg(theme::color(theme::SURFACE_HOVER))
                .child(icon(glyph, if mobile { 17.0 } else { 19.0 }, theme::ORANGE)),
        )
        .child(label)
        .child(right)
        .into_element()
}

fn progress_bar(fraction: Option<u8>, receiving: bool, mobile: bool) -> AnyElement {
    let accent = if receiving { theme::PINK } else { theme::LIME };
    let indicator = view().h_full().rounded_full().bg(theme::color(accent));
    view()
        .relative()
        .flex_1()
        .min_w(px(0.0))
        .h(px(if mobile { 8.0 } else { 10.0 }))
        .rounded_full()
        .overflow_hidden()
        .bg(theme::color(theme::PROGRESS_TRACK))
        .child(
            nsh_base::progress()
                .absolute()
                .inset_0()
                .w_full()
                .h_full()
                .value(f32::from(fraction.unwrap_or(0)))
                .indeterminate(fraction.is_none())
                .accessibility_label(t!("transfer_screen.title").to_string())
                .track_class("absolute inset-0")
                .indicator_class("h-full"),
        )
        .child(indicator.w(relative(f32::from(fraction.unwrap_or(0)) / 100.0)))
        .into_element()
}
