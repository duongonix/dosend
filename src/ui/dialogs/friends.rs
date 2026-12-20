use crate::{app::AppState, ui::theme};
use nsh_core::{element::input, prelude::*};
use rust_i18n::t;

pub(super) fn add_body(state: AppState) -> AnyElement {
    view()
        .flex_col()
        .gap(px(12.0))
        .child(
            input()
                .w_full()
                .h(px(46.0))
                .px(px(12.0))
                .rounded(px(18.0))
                .bg(theme::color(theme::BACKGROUND))
                .placeholder(t!("devices.friend_id_placeholder").to_string())
                .placeholder_color(rgb(theme::SECONDARY))
                .text_color(theme::color(theme::TEXT))
                .value(move || state.friend_device_id_draft.get())
                .on_change(move |value: &str| state.friend_device_id_draft.set(value.to_owned())),
        )
        .into_element()
}
