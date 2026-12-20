use crate::{
    app::{AppState, DialogKind},
    ui::{
        icons::{Icon, icon},
        theme,
    },
};
use nsh_base::button;
use nsh_core::{
    element::{ImageAsset, ResizeMode},
    prelude::*,
};
use rust_i18n::t;

const DESKTOP_ART: ImageAsset = asset!("home/ad-desktop.png");
const MOBILE_ART: ImageAsset = asset!("home/ad-mobile.png");

pub(super) fn desktop_banner(state: AppState) -> AnyElement {
    desktop_card(state).into_element()
}

pub(super) fn mobile_banner(state: AppState) -> AnyElement {
    mobile_card(state).into_element()
}

fn desktop_card(state: AppState) -> impl IntoElement {
    view()
        .relative()
        .w_full()
        .h(px(226.0))
        .rounded(px(32.0))
        .bg(theme::color(theme::BLUE))
        .overflow_hidden()
        .child(
            image(DESKTOP_ART)
                .absolute()
                .inset_0()
                .w_full()
                .h_full()
                .object_fit(ResizeMode::Cover),
        )
        .child(
            view()
                .relative()
                .h_full()
                .justify_center()
                .p(px(24.0))
                .child(ad_copy(state, false)),
        )
}

fn mobile_card(state: AppState) -> impl IntoElement {
    view()
        .relative()
        .w_full()
        .h(px(166.0))
        .rounded(px(28.0))
        .bg(theme::color(theme::BLUE))
        .overflow_hidden()
        .child(
            image(MOBILE_ART)
                .absolute()
                .inset_0()
                .w_full()
                .h_full()
                .object_fit(ResizeMode::Cover),
        )
        .child(
            view()
                .relative()
                .flex_col()
                .items_start()
                .gap(px(7.0))
                .p(px(14.0))
                .pr(px(88.0))
                .child(advertisement_label())
                .child(
                    text(t!("home.advertisement.title").to_string())
                        .text_size(px(21.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::color(theme::TEXT)),
                )
                .child(
                    text(t!("home.advertisement.description").to_string())
                        .text_size(px(12.0))
                        .text_color(theme::color(theme::SECONDARY)),
                )
                .child(learn_more_button(state, true)),
        )
}

fn ad_copy(state: AppState, mobile: bool) -> impl IntoElement {
    let heading_size = if mobile { 21.0 } else { 27.0 };
    let description_size = if mobile { 12.0 } else { 14.0 };
    view()
        .flex_1()
        .min_w(px(0.0))
        .items_start()
        .gap(px(if mobile { 8.0 } else { 12.0 }))
        .child(advertisement_label())
        .child(
            text(t!("home.advertisement.title").to_string())
                .text_size(px(heading_size))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::color(theme::TEXT)),
        )
        .child(
            text(t!("home.advertisement.description").to_string())
                .text_size(px(description_size))
                .text_color(theme::color(theme::SECONDARY)),
        )
        .child(learn_more_button(state, mobile))
}

fn advertisement_label() -> impl IntoElement {
    view()
        .test_id("advertisement-badge")
        .flex_shrink_0()
        .px(px(10.0))
        .py(px(4.0))
        .rounded_full()
        .bg(theme::color(theme::LAVENDER))
        .child(
            text(t!("home.advertisement.label").to_string())
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::color(theme::DARK)),
        )
}

fn learn_more_button(state: AppState, compact: bool) -> impl IntoElement {
    button()
        .test_id("advertisement-learn-more")
        .flex_shrink_0()
        .relative()
        .flex_row()
        .items_center()
        .justify_center()
        .gap_2()
        .px(px(if compact { 13.0 } else { 17.0 }))
        .py(px(if compact { 8.0 } else { 10.0 }))
        .rounded_full()
        .bg(theme::color(theme::LIME))
        .hover(|style| style.bg(theme::color(theme::accent_hover(theme::LIME))))
        .active(|style| style.opacity(0.78))
        .accessibility_label(t!("home.advertisement.learn_more").to_string())
        .on_press(move || state.dialog.set(Some(DialogKind::AboutAdvertisement)))
        .child(
            text(t!("home.advertisement.learn_more").to_string())
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::color(theme::DARK)),
        )
        .child(icon(Icon::ArrowRight, 14.0, theme::DARK))
}
