use nsh_base::{button, tooltip};
use nsh_core::prelude::*;
use rust_i18n::t;

use crate::{
    app::AppState,
    ui::{
        components::section_heading,
        icons::{Icon, icon},
        theme,
    },
};

pub(super) fn friend_requests_panel(state: AppState, action_owner: Owner) -> AnyElement {
    dynamic(move || {
        let requests = state.friend_requests.get();
        let active_action = state.friend_action_request.get();
        let busy = active_action.is_some();
        if requests.is_empty() {
            return view().hidden().into_element();
        }
        view()
            .flex_col()
            .gap(px(8.0))
            .child(section_heading(
                t!("devices.incoming_friend_requests").to_string(),
                None,
            ))
            .children(requests.into_iter().map(|request| {
                let name = request.display_name.clone();
                let status = if request.online {
                    t!("device.status.online").to_string()
                } else {
                    t!("device.status.offline").to_string()
                };
                let id = request.id;
                let accept_owner = action_owner;
                let decline_owner = action_owner;
                let accepting = active_action == Some((id, true));
                let declining = active_action == Some((id, false));
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(18.0))
                    .bg(theme::color(theme::SURFACE))
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .gap(px(2.0))
                            .child(
                                text(name)
                                    .number_of_lines(1)
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme::color(theme::TEXT)),
                            )
                            .child(
                                text(format!("{} · {status}", request.device_id))
                                    .text_size(px(10.0))
                                    .text_color(theme::color(theme::SECONDARY)),
                            ),
                    )
                    .child(friend_request_button(
                        if accepting {
                            t!("devices.accepting_friend_request").to_string()
                        } else {
                            t!("incoming.accept").to_string()
                        },
                        !busy,
                        true,
                        move || {
                            accept_owner.run(|| state.decide_internet_friend_request(id, true));
                        },
                    ))
                    .child(friend_request_button(
                        if declining {
                            t!("devices.declining_friend_request").to_string()
                        } else {
                            t!("incoming.decline").to_string()
                        },
                        !busy,
                        false,
                        move || {
                            decline_owner.run(|| state.decide_internet_friend_request(id, false));
                        },
                    ))
                    .into_element()
            }))
            .into_element()
    })
    .into_element()
}

fn friend_request_button(
    label: String,
    enabled: bool,
    accept: bool,
    action: impl Fn() + 'static,
) -> AnyElement {
    let accent = if accept { theme::LIME } else { theme::ERROR };
    button()
        .flex_shrink_0()
        .px(px(12.0))
        .py(px(12.0))
        .rounded_full()
        .bg(theme::color(if enabled { accent } else { theme::SURFACE }))
        .disabled(!enabled)
        .hover(|style| {
            style.bg(theme::color(if enabled {
                theme::accent_hover(accent)
            } else {
                theme::SURFACE_HOVER
            }))
        })
        .active(|style| style.opacity(0.85))
        .accessibility_label(label.clone())
        .on_press(action)
        .child(
            text(label)
                .text_size(px(10.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::color(if !enabled {
                    theme::SECONDARY
                } else if accept {
                    theme::DARK
                } else {
                    theme::WHITE
                })),
        )
        .into_element()
}

pub(super) fn device_action_button(
    glyph: Icon,
    label: String,
    mobile: bool,
    action: impl Fn() + 'static,
) -> AnyElement {
    let control = button()
        .p(px(11.5))
        .items_center()
        .justify_center()
        .rounded(px(15.0))
        .bg(theme::color(theme::SURFACE_ELEVATED))
        .hover(|style| style.bg(theme::color(theme::SURFACE_HOVER)))
        .active(|style| style.opacity(0.72))
        .accessibility_label(label.clone())
        .on_press(action)
        .child(icon(glyph, 21.0, theme::TEXT))
        .into_element();
    if mobile {
        control
    } else {
        view()
            .tooltip(
                tooltip().child(
                    text(label)
                        .text_size(px(12.0))
                        .p(px(6.0))
                        .bg(theme::color(theme::SURFACE_ELEVATED)),
                ),
            )
            .child(control)
            .into_element()
    }
}
