use crate::ui::theme;
use nsh_base::{
    carousel, carousel_content, carousel_item, carousel_pagination, carousel_pagination_item,
};
use nsh_core::prelude::*;
use rust_i18n::t;

pub(super) fn banner(mobile: bool) -> impl IntoElement {
    let height = if mobile { 166.0 } else { 190.0 };
    let labels = [
        t!("home.network_banner.slide_one").to_string(),
        t!("home.network_banner.slide_two").to_string(),
        t!("home.network_banner.slide_three").to_string(),
    ];
    carousel()
        .test_id("home-ad-carousel")
        .accessibility_label(t!("home.network_banner.label").to_string())
        .looping(true)
        .w_full()
        .gap(px(8.0))
        .child(
            carousel_content().w_full().h(px(height)).child(
                labels
                    .iter()
                    .map(|label| {
                        carousel_item()
                            .accessibility_label(label.clone())
                            .w_full()
                            .h_full()
                            .child(
                                view()
                                    .relative()
                                    .w_full()
                                    .h_full()
                                    .rounded(px(if mobile { 28.0 } else { 32.0 }))
                                    .bg(theme::color(theme::ORANGE))
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        text(label.clone())
                                            .text_size(px(if mobile { 28.0 } else { 38.0 }))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(theme::color(theme::DARK)),
                                    )
                                    .child(
                                        view()
                                            .absolute()
                                            .top(px(14.0))
                                            .left(px(14.0))
                                            .rounded_full()
                                            .bg(theme::color(theme::DARK))
                                            .px(px(10.0))
                                            .py(px(4.0))
                                            .child(
                                                text(t!("home.network_banner.label").to_string())
                                                    .text_size(px(11.0))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(theme::color(theme::WHITE)),
                                            ),
                                    ),
                            )
                            .into_element()
                    })
                    .collect::<Vec<_>>(),
            ),
        )
        .child(
            carousel_pagination()
                .flex_row()
                .justify_center()
                .gap(px(8.0))
                .child(
                    (0..3)
                        .map(|index| {
                            carousel_pagination_item()
                                .index(index)
                                .accessibility_label(labels[index as usize].clone())
                                .p(px(5.0))
                                .rounded_full()
                                .bg(theme::color(theme::SECONDARY))
                                .selected_style(|style| style.bg(theme::color(theme::ORANGE)))
                                .child(view().size(px(4.0)))
                                .into_element()
                        })
                        .collect::<Vec<_>>(),
                ),
        )
}
