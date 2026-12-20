use crate::{
    domain::{request::TransferRequest, send::format_size, transfer::Progress},
    ui::theme,
};
use nsh_core::prelude::*;
use rust_i18n::t;

const SEGMENTS: usize = 14;

pub fn hero(
    request: &TransferRequest,
    progress: &Progress,
    receiving: bool,
    mobile: bool,
) -> AnyElement {
    use crate::domain::transfer::{Status, percent};
    let fraction = percent(
        progress.bytes(),
        request.total_size,
        progress.status == Status::Completed,
    );
    let amount = format!(
        "{} / {}",
        format_size(progress.bytes()),
        request
            .total_size
            .map(format_size)
            .unwrap_or_else(|| t!("files.unknown").to_string())
    );
    let speed = if progress.status.active() {
        format!("{}/s", format_size(progress.speed()))
    } else {
        t!("transfer_screen.speed_unknown").to_string()
    };
    view()
        .test_id("transfer-progress-card")
        .relative()
        .h(px(if mobile { 236.0 } else { 252.0 }))
        .flex_shrink_0()
        .overflow_hidden()
        .rounded(px(28.0))
        .p(px(if mobile { 18.0 } else { 24.0 }))
        .child(background())
        .child(
            view()
                .relative()
                .flex_col()
                .h_full()
                .justify_between()
                .child(
                    view()
                        .flex_1()
                        .min_h(px(0.0))
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .justify_center()
                                .gap(px(4.0))
                                .child(
                                    text(status_heading(progress.status, receiving))
                                        .number_of_lines(1)
                                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                                        .text_size(px(if mobile { 13.0 } else { 16.0 }))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme::color(theme::DARK)),
                                )
                                .child(
                                    text(
                                        fraction
                                            .map(|value| format!("{value}%"))
                                            .unwrap_or_else(|| "—".to_string()),
                                    )
                                    .number_of_lines(1)
                                    .text_size(px(if mobile { 66.0 } else { 88.0 }))
                                    .font_weight(FontWeight::BLACK)
                                    .text_color(theme::color(theme::DARK)),
                                ),
                        )
                        .child(rocket(mobile)),
                )
                .child(segments(fraction, mobile))
                .child(if mobile {
                    view()
                        .mt(px(6.0))
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(stat(amount, true))
                        .child(stat(speed, true))
                        .into_element()
                } else {
                    view()
                        .mt(px(6.0))
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .child(stat(amount, false))
                        .child(
                            text("·")
                                .text_size(px(18.0))
                                .text_color(theme::color(theme::DARK)),
                        )
                        .child(stat(speed, false))
                        .into_element()
                }),
        )
        .into_element()
}

fn status_heading(status: crate::domain::transfer::Status, receiving: bool) -> String {
    use crate::domain::transfer::Status;
    match status {
        Status::Transferring => t!(if receiving {
            "transfer_screen.receiving"
        } else {
            "transfer_screen.sending"
        })
        .to_string(),
        other => t!(other.key()).to_string(),
    }
    .to_uppercase()
}

fn background() -> AnyElement {
    view()
        .absolute()
        .inset_0()
        .w_full()
        .h_full()
        .bg(theme::color(theme::LIME))
        .into_element()
}

fn rocket(mobile: bool) -> AnyElement {
    svg(asset!("transfer/rocket.svg"))
        .w(px(if mobile { 76.0 } else { 112.0 }))
        .h(px(if mobile { 76.0 } else { 112.0 }))
        .flex_shrink_0()
        .into_element()
}

fn segments(fraction: Option<u8>, mobile: bool) -> AnyElement {
    let fill = f32::from(fraction.unwrap_or(0)) / 100.0 * SEGMENTS as f32;
    let track = 0xA5CA39;
    let blocks = (0..SEGMENTS)
        .map(|index| {
            let amount = (fill - index as f32).clamp(0.0, 1.0);
            view()
                .relative()
                .flex_1()
                .min_w(px(0.0))
                .h(px(if mobile { 13.0 } else { 16.0 }))
                .rounded(px(5.0))
                .overflow_hidden()
                .bg(theme::color(track))
                .child(
                    view()
                        .w(relative(amount))
                        .h_full()
                        .bg(theme::color(theme::DARK)),
                )
                .into_element()
        })
        .collect::<Vec<_>>();
    view()
        .flex_row()
        .gap(px(if mobile { 4.0 } else { 6.0 }))
        .children(blocks)
        .into_element()
}

fn stat(value: String, mobile: bool) -> AnyElement {
    text(value)
        .number_of_lines(1)
        .text_overflow(nsh_core::EllipsizeMode::Tail)
        .text_size(px(if mobile { 14.0 } else { 18.0 }))
        .font_weight(FontWeight::BOLD)
        .text_color(theme::color(theme::DARK))
        .into_element()
}
