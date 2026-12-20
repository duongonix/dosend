use nsh_base::button;
use nsh_core::{element::virtual_list, prelude::*};
use rust_i18n::t;

use crate::{
    app::AppState,
    domain::send::SendFlowStep,
    ui::{
        icons::{Icon, icon},
        theme,
    },
};

use super::{back_to_content, choose_paths, close_flow, components, start_transfer};

pub fn desktop_dialog(state: AppState) -> AnyElement {
    super::confirmation::desktop_dialog(state)
}

pub fn mobile_screen(state: AppState) -> AnyElement {
    components::mobile_page(
        view()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .child(mobile_header(state))
            .child(
                scroll().flex_1().min_h(px(0.0)).px(px(16.0)).child(
                    view()
                        .flex_col()
                        .gap(px(12.0))
                        .pb(px(16.0))
                        .child(selected_files_block(state, true))
                        .child(crate::ui::components::device_filter_tabs(state))
                        .child(device_list_heading(state))
                        .child(device_list(state)),
                ),
            )
            .child(mobile_footer(state)),
    )
    .into_element()
}

fn mobile_header(state: AppState) -> impl IntoElement {
    view()
        .h(px(64.0))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .pr(px(16.0))
        .child(view().ml(px(8.0)).child(crate::ui::components::icon_button(
            Icon::ArrowLeft,
            t!("common.back").to_string(),
            move || back_to_content(state),
        )))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .flex_col()
                .justify_center()
                .gap(px(2.0))
                .child(
                    text(t!("send.selected_items").to_string())
                        .number_of_lines(1)
                        .text_size(px(16.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(theme::TEXT)),
                )
                .child(dynamic(move || {
                    let locale = state.language.get().code();
                    let summary = state
                        .send_draft
                        .with(|draft| super::summary::draft_summary(draft, locale));
                    text(summary)
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::color(theme::SECONDARY))
                })),
        )
}

fn selected_files_block(state: AppState, _mobile: bool) -> impl IntoElement {
    dynamic(move || {
        let items = state.send_draft.get().items;
        let count = items.len();
        let row_height = theme::FILE_ROW_MOBILE_HEIGHT;
        // Keep the nearby-device section visible when returning from the picker.
        let available = (nsh_core::element::window().height.0 - 430.0).max(row_height);
        let height = if count == 0 {
            theme::FILE_LIST_MOBILE_EMPTY_HEIGHT
        } else {
            (count.min(theme::FILE_LIST_MOBILE_VISIBLE_ROWS) as f32 * row_height).min(available)
        };
        let list = if count == 0 {
            components::empty_files().into_element()
        } else if count as f32 * row_height <= height {
            view()
                .flex_col()
                .children(
                    items
                        .into_iter()
                        .map(|item| components::file_row(state, item, true)),
                )
                .into_element()
        } else {
            // VirtualList is already a scroll viewport. It must receive a concrete height.
            virtual_list(count, move |position| {
                // NSH keeps a cell alive when its position changes. Bind both the
                // position and current draft instead of capturing an item snapshot.
                dynamic(move || {
                    let index = position.index();
                    state
                        .send_draft
                        .with(|draft| draft.items.get(index).cloned())
                        .map(|item| components::file_row(state, item, true).into_element())
                        .unwrap_or_else(|| view().into_element())
                })
            })
            .test_id("mobile-selected-files-scroll")
            .keys(move || {
                state
                    .send_draft
                    .with(|draft| draft.items.iter().map(|item| item.id.0).collect::<Vec<_>>())
            })
            .h(px(height))
            .estimated_item_size(px(row_height))
            .into_element()
        };
        view()
            .test_id("mobile-selected-files")
            .flex_col()
            .flex_shrink_0()
            .gap(px(6.0))
            .child(
                view()
                    .h(px(height))
                    .flex_shrink_0()
                    .rounded(px(12.0))
                    .overflow_hidden()
                    .bg(theme::color(theme::SURFACE))
                    .child(list),
            )
            .child(add_more_button(state))
    })
}

fn add_more_button(state: AppState) -> impl IntoElement {
    button()
        .test_id("mobile-add-more")
        .self_end()
        .px(px(14.0))
        .py(px(11.0))
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .rounded(px(10.0))
        .bg(theme::color(theme::SURFACE))
        .hover(|style| style.bg(theme::color(theme::SURFACE_HOVER)))
        .accessibility_label(t!("send.add_more_files").to_string())
        .disabled(move || {
            state.picker_open.get()
                || state
                    .request_state
                    .with(crate::domain::request::RequestState::blocks_submission)
        })
        .on_press(move || {
            let kind = state.send_draft.with_untracked(|draft| draft.content_type);
            let kind = if kind == crate::domain::send::ContentType::Text {
                crate::domain::send::ContentType::Files
            } else {
                kind
            };
            choose_paths(state, kind, SendFlowStep::RecipientSelection);
        })
        .child(icon(Icon::Plus, 16.0, theme::PRIMARY_LIGHT))
        .child(
            text(t!("send.add_more_files").to_string())
                .text_size(px(12.0))
                .text_color(theme::color(theme::PRIMARY_LIGHT)),
        )
}

fn device_list(state: AppState) -> impl IntoElement {
    dynamic(move || {
        let tab = state.device_list_tab.get();
        let devices = crate::ui::components::devices_for_tab(state, tab);
        if devices.is_empty() {
            let (title, hint) = match tab {
                crate::app::DeviceListTab::Recent => ("send.no_devices", "send.same_network"),
                crate::app::DeviceListTab::Connected => {
                    ("devices.no_qr_connected", "devices.no_connected_hint")
                }
                crate::app::DeviceListTab::Favorites => {
                    ("devices.no_favorites", "devices.no_favorites_hint")
                }
                crate::app::DeviceListTab::Friends => {
                    ("devices.no_friends", "devices.no_friends_hint")
                }
            };
            crate::ui::components::empty_state(
                t!(title).to_string(),
                t!(hint).to_string(),
                Icon::Desktop,
            )
            .into_element()
        } else {
            view()
                .flex_col()
                .gap(px(6.0))
                .children(
                    devices
                        .into_iter()
                        .map(|device| components::device_row(state, device)),
                )
                .into_element()
        }
    })
}

fn device_list_heading(state: AppState) -> impl IntoElement {
    dynamic(move || {
        let tab = state.device_list_tab.get();
        let count = crate::ui::components::devices_for_tab(state, tab).len();
        let key = match tab {
            crate::app::DeviceListTab::Recent => "devices.nearby_count",
            crate::app::DeviceListTab::Connected => "devices.qr_connected_count",
            crate::app::DeviceListTab::Favorites => "devices.favorite_count",
            crate::app::DeviceListTab::Friends => "devices.friend_count",
        };
        text(t!(key, count = count).to_string())
            .text_size(px(15.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme::color(theme::TEXT))
    })
}

fn mobile_footer(state: AppState) -> impl IntoElement {
    view()
        .flex_col()
        .items_end()
        .gap(px(4.0))
        .p(px(16.0))
        .border_color(theme::color(theme::BORDER_SUBTLE))
        .child(
            view()
                .w_full()
                .flex_row()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .child(components::secondary_button(
                    t!("common.cancel").to_string(),
                    move || close_flow(state),
                ))
                .child(super::p2p_button::action(state))
                .child(send_button(state)),
        )
        .child(super::p2p_button::status_hint(state))
}

fn send_button(state: AppState) -> AnyElement {
    dynamic(move || {
        let enabled = state.can_send();
        let label = if super::action_state::waiting_action(state)
            == Some(super::action_state::SendAction::Local)
        {
            t!("request.waiting_button").to_string()
        } else if state.send_busy.get() {
            t!("send.preparing_files").to_string()
        } else {
            t!("send.send").to_string()
        };
        components::primary_button_variant(label, enabled, move || start_transfer(state), false)
            .test_id("send-request-submit")
            .into_element()
    })
    .into_element()
}
