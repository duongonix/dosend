use crate::ui::{
    icons::{Icon, icon},
    theme,
};
use nsh_base::button;
use nsh_core::prelude::*;
use rust_i18n::t;

pub fn body() -> AnyElement {
    let manifest = serde_json::from_str::<serde_json::Value>(include_str!("../../../nsh.json"))
        .unwrap_or_default();
    let name = manifest
        .get("name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("Dosend")
        .to_owned();
    let version = manifest
        .get("version")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("—")
        .to_owned();

    view()
        .flex_col()
        .gap(px(12.0))
        .child(info_row(t!("dialogs.app_name").to_string(), name))
        .child(info_row(t!("dialogs.version").to_string(), version))
        .child(info_row(
            t!("dialogs.author").to_string(),
            "DuongOnix".to_owned(),
        ))
        .child(info_row(
            t!("dialogs.gmail").to_string(),
            "duongonixx@gmail.com".to_owned(),
        ))
        .into_element()
}

pub fn actions() -> AnyElement {
    view()
        .w_full()
        .flex_row()
        .justify_end()
        .gap(px(8.0))
        .child(action(
            "app-info-website",
            t!("dialogs.visit_website").to_string(),
            Icon::Link,
            theme::LIME,
        ))
        .child(action(
            "app-info-donate",
            t!("dialogs.donate_website").to_string(),
            Icon::Star,
            theme::BLUE,
        ))
        .into_element()
}

fn info_row(label: String, value: String) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(3.0))
        .child(
            text(label)
                .text_size(px(11.0))
                .text_color(theme::color(theme::SECONDARY)),
        )
        .child(
            text(value)
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .text_size(px(14.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::color(theme::TEXT)),
        )
}

fn action(id: &'static str, label: String, glyph: Icon, accent: u32) -> impl IntoElement {
    button()
        .test_id(id)
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .px(px(10.0))
        .py(px(12.0))
        .rounded_full()
        .bg(theme::color(accent))
        .hover(|style| style.bg(theme::color(theme::accent_hover(accent))))
        .accessibility_label(label.clone())
        .on_press(|| {})
        .child(icon(glyph, 15.0, theme::accent_foreground(accent)))
        .child(
            text(label)
                .number_of_lines(1)
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::color(theme::accent_foreground(accent))),
        )
}
