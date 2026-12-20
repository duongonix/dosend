use crate::{app::AppState, services::transport::TransportPreference};
use nsh_base::{SelectItem, select};
use nsh_core::prelude::*;
use rust_i18n::t;

use super::super::{
    icons::{Icon, icon},
    theme,
};

pub(super) fn transport_setting(state: AppState) -> AnyElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .p(px(16.0))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(4.0))
                .child(
                    text(t!("settings.transport_preference").to_string())
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(theme::TEXT)),
                )
                .child(
                    text(t!("settings.transport_preference_hint").to_string())
                        .text_size(px(11.0))
                        .text_color(theme::color(theme::SECONDARY)),
                ),
        )
        .child(transport_selector(state))
        .into_element()
}

fn transport_selector(state: AppState) -> impl IntoElement {
    select()
        .test_id("settings-transport-select")
        .w(px(184.0))
        .max_w(relative(1.0))
        .flex_shrink_0()
        .popup_class("rounded-3xl bg-[#202020] p-2")
        .list_class("gap-1")
        .item_class(
            "rounded-2xl px-3 py-3 text-sm text-[#F5F5EF] focus:bg-[#252525] selected:bg-[#D1FF45] selected:text-[#090909] selected:focus:bg-[#DDFF73]",
        )
        .items(vec![
            SelectItem::new("automatic", t!("settings.transport_automatic").to_string()),
            SelectItem::new("tcp-tls", t!("settings.transport_tcp_tls").to_string()),
            SelectItem::new("quic", t!("settings.transport_quic").to_string()),
        ])
        .value(move || {
            Some(SharedString::from(match state.settings.get().transport_preference {
                TransportPreference::Automatic => "automatic",
                TransportPreference::TcpTls => "tcp-tls",
                TransportPreference::Quic => "quic",
            }))
        })
        .accessibility_label(t!("settings.transport_preference").to_string())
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
                .focus_visible(|style| style.border_color(theme::color(theme::PRIMARY_LIGHT)))
                .child(
                    text(move || {
                        let preference = state.settings.get().transport_preference;
                        match preference {
                            TransportPreference::Automatic => {
                                t!("settings.transport_automatic").to_string()
                            }
                            TransportPreference::TcpTls => {
                                t!("settings.transport_tcp_tls").to_string()
                            }
                            TransportPreference::Quic => {
                                t!("settings.transport_quic").to_string()
                            }
                        }
                    })
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::color(theme::TEXT)),
                )
                .child(icon(Icon::ChevronDown, 15.0, theme::SECONDARY)),
        )
        .on_change(move |value: &Option<SharedString>| match value.as_deref() {
            Some("automatic") => state.set_transport_preference(TransportPreference::Automatic),
            Some("tcp-tls") => state.set_transport_preference(TransportPreference::TcpTls),
            Some("quic") => state.set_transport_preference(TransportPreference::Quic),
            _ => {}
        })
}
