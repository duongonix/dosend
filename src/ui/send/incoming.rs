use super::{close_flow, components};
use crate::{
    app::AppState,
    ui::{
        icons::{Icon, icon},
        theme,
    },
};
use nsh_core::prelude::*;
use rust_i18n::t;

pub fn mobile_screen(state: AppState) -> AnyElement {
    components::mobile_page(
        view()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .child(components::flow_header(
                t!("incoming.title").to_string(),
                move || close_flow(state),
                move || close_flow(state),
            ))
            .child(
                view()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .p(px(24.0))
                    .gap(px(16.0))
                    .child(icon(Icon::Download, 42.0, theme::CYAN))
                    .child(
                        text(t!("request.receive_ready").to_string())
                            .text_size(px(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::color(theme::TEXT)),
                    )
                    .child(
                        text(t!("request.receive_hint").to_string())
                            .text_size(px(13.0))
                            .text_color(theme::color(theme::SECONDARY)),
                    ),
            ),
    )
    .into_element()
}
