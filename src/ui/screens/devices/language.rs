use crate::app::{AppLanguage, AppState};
use nsh_base::{SelectItem, select};
use nsh_core::prelude::*;
use rust_i18n::t;

use super::super::super::icons::{Icon, icon};
use super::super::super::theme;

pub(super) fn language_setting(state: AppState) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .p(px(16.0))
        .rounded(px(24.0))
        .bg(theme::color(theme::SURFACE))
        .child(
            text(t!("settings.language").to_string())
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::color(theme::TEXT)),
        )
        .child(language_selector(state))
}

fn language_selector(state: AppState) -> impl IntoElement {
    select()
        .test_id("settings-language-select")
        .w(px(184.0))
        .max_w(relative(1.0))
        .flex_shrink_0()
        .popup_class("rounded-3xl bg-[#202020] p-2")
        .list_class("gap-1")
        .item_class(
            "rounded-2xl px-3 py-3 text-sm text-[#F5F5EF] focus:bg-[#252525] selected:bg-[#D1FF45] selected:text-[#090909] selected:focus:bg-[#DDFF73]",
        )
        .items(vec![
            SelectItem::new("en", t!("settings.english").to_string()),
            SelectItem::new("vi", t!("settings.vietnamese").to_string()),
        ])
        .value(move || Some(SharedString::from(state.language.get().code())))
        .accessibility_label(t!("settings.language").to_string())
        .trigger(
            view()
                .h(px(48.0))
                .w_full()
                .flex_row()
                .items_center()
                .justify_between()
                .px(px(12.0))
                .rounded(px(20.0))
                .bg(theme::color(theme::INPUT))
                .hover(|style| style.bg(theme::color(theme::SURFACE_HOVER)))
                .focus_visible(|s| s.border_color(theme::color(theme::PRIMARY_LIGHT)))
                .child(
                    text(move || match state.language.get() {
                        AppLanguage::English => t!("settings.english").to_string(),
                        AppLanguage::Vietnamese => t!("settings.vietnamese").to_string(),
                    })
                    .text_size(px(13.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::color(theme::TEXT)),
                )
                .child(icon(Icon::ChevronDown, 15.0, theme::SECONDARY)),
        )
        .on_change(move |value: &Option<SharedString>| match value.as_deref() {
            Some("en") => state.set_language(AppLanguage::English),
            Some("vi") => state.set_language(AppLanguage::Vietnamese),
            _ => {}
        })
}
