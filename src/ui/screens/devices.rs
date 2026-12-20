mod errors;
mod friends;
mod language;
mod network;
use errors::localized_settings_error;
use friends::{device_action_button, friend_requests_panel};
use language::language_setting;

use crate::app::{AppState, DialogKind};
use nsh_core::prelude::*;
use rust_i18n::t;

use super::super::{
    components::{
        centered_page, device_card, device_filter_tabs, devices_for_tab, empty_state, icon_button,
        network_status, page_heading, section_heading, settings_toggle_with_action,
    },
    icons::Icon,
    theme,
};
pub(super) fn devices_screen(state: AppState, mobile: bool) -> impl IntoElement {
    let action_owner = Owner::current();
    centered_page(
        view()
            .flex_col()
            .gap(px(20.0))
            .p(px(if mobile { 16.0 } else { 28.0 }))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(view().flex_1().min_w(px(0.0)).child(page_heading(
                        t!("nav.devices").to_string(),
                        t!("devices.description").to_string(),
                    )))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .flex_shrink_0()
                            .gap(px(9.0))
                            .child(device_action_button(
                                Icon::Plus,
                                t!("devices.manual_connect").to_string(),
                                mobile,
                                move || state.dialog.set(Some(DialogKind::ManualConnect)),
                            ))
                            .child(device_action_button(
                                Icon::Link,
                                t!("devices.add_friend").to_string(),
                                mobile,
                                move || {
                                    state.friend_action_message.set(None);
                                    state.dialog.set(Some(DialogKind::AddFriend));
                                },
                            ))
                            .child(device_action_button(
                                Icon::Refresh,
                                t!("common.refresh_devices").to_string(),
                                mobile,
                                move || {
                                    state.discovery_refresh.update(|value| *value += 1);
                                    state.refresh_internet_friends();
                                },
                            )),
                    ),
            )
            .child(dynamic(move || {
                state
                    .cloudflare_device_id
                    .get()
                    .map(|device_id| {
                        let copy_id = device_id.clone();
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .px(px(12.0))
                            .py(px(9.0))
                            .rounded(px(16.0))
                            .bg(theme::color(theme::SURFACE))
                            .child(
                                text(
                                    t!("devices.my_device_id", device_id = device_id.clone())
                                        .to_string(),
                                )
                                .text_size(px(12.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme::color(theme::TEXT)),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .gap(px(6.0))
                                    .child(device_action_button(
                                        Icon::Clipboard,
                                        t!("devices.copy_device_id").to_string(),
                                        mobile,
                                        move || {
                                            drop(set_clipboard(copy_id.clone()));
                                        },
                                    ))
                                    .child(device_action_button(
                                        Icon::Qr,
                                        t!("devices.show_device_qr").to_string(),
                                        mobile,
                                        move || state.dialog.set(Some(DialogKind::Qr)),
                                    )),
                            )
                            .into_element()
                    })
                    .unwrap_or_else(|| {
                        device_action_button(
                            Icon::Qr,
                            t!("devices.show_device_qr").to_string(),
                            mobile,
                            move || state.dialog.set(Some(DialogKind::Qr)),
                        )
                        .into_element()
                    })
            }))
            .child(device_filter_tabs(state))
            .child(dynamic(move || {
                let snapshot = state.discovery.get();
                let tab = state.device_list_tab.get();
                let devices = devices_for_tab(state, tab);
                let count = devices.len();
                let heading_key = match tab {
                    crate::app::DeviceListTab::Recent => "devices.nearby_count",
                    crate::app::DeviceListTab::Connected => "devices.qr_connected_count",
                    crate::app::DeviceListTab::Favorites => "devices.favorite_count",
                    crate::app::DeviceListTab::Friends => "devices.friend_count",
                };
                let cards = devices
                    .into_iter()
                    .map(|device| device_card(state, device, mobile))
                    .collect::<Vec<_>>();
                let content = if cards.is_empty() {
                    match tab {
                        crate::app::DeviceListTab::Connected => empty_state(
                            t!("devices.no_qr_connected").to_string(),
                            t!("devices.no_connected_hint").to_string(),
                            Icon::Qr,
                        ),
                        crate::app::DeviceListTab::Favorites => empty_state(
                            t!("devices.no_favorites").to_string(),
                            t!("devices.no_favorites_hint").to_string(),
                            Icon::Star,
                        ),
                        crate::app::DeviceListTab::Friends => empty_state(
                            t!("devices.no_friends").to_string(),
                            t!("devices.no_friends_hint").to_string(),
                            Icon::User,
                        ),
                        crate::app::DeviceListTab::Recent => empty_state(
                            t!("send.no_devices").to_string(),
                            t!("send.same_network").to_string(),
                            Icon::Desktop,
                        ),
                    }
                    .into_element()
                } else {
                    view()
                        .flex_col()
                        .gap(px(if mobile { 9.0 } else { 10.0 }))
                        .children(cards)
                        .into_element()
                };
                let content = if tab == crate::app::DeviceListTab::Friends {
                    view()
                        .flex_col()
                        .gap(px(10.0))
                        .child(friend_requests_panel(state, action_owner))
                        .child(content)
                        .into_element()
                } else {
                    content
                };
                view()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(section_heading(
                                t!(heading_key, count = count).to_string(),
                                None,
                            ))
                            .child(if tab == crate::app::DeviceListTab::Recent {
                                network_status(discovery_status_label(&snapshot.status))
                                    .into_element()
                            } else {
                                view().into_element()
                            }),
                    )
                    .child(content)
                    .into_element()
            })),
    )
}

pub(super) fn settings_screen(state: AppState, mobile: bool) -> impl IntoElement {
    centered_page(
        view()
            .flex_col()
            .gap(px(18.0))
            .p(px(if mobile { 16.0 } else { 28.0 }))
            .child(page_heading(
                t!("nav.settings").to_string(),
                t!("settings.description").to_string(),
            ))
            .child(language_setting(state))
            .child(settings_group(
                t!("settings.general").to_string(),
                [
                    settings_toggle_with_action(
                        t!("settings.network_presence").to_string(),
                        t!("settings.network_presence_hint").to_string(),
                        move || state.visible_on_network.get(),
                        move |value| state.set_visible_on_network(value),
                    ),
                    settings_toggle_with_action(
                        t!("settings.notifications").to_string(),
                        t!("settings.notifications_hint").to_string(),
                        move || state.notifications.get(),
                        move |value| state.set_notifications(value),
                    ),
                ],
            ))
            .child(settings_group(
                t!("settings.receive").to_string(),
                [
                    settings_toggle_with_action(
                        t!("settings.quick_save").to_string(),
                        t!("settings.quick_save_hint").to_string(),
                        move || state.settings.get().receive.quick_save,
                        move |value| {
                            if !value {
                                state.set_quick_save(false);
                            } else if state.settings.get_untracked().quick_save_confirmed {
                                state.set_quick_save(true);
                            } else {
                                state
                                    .dialog
                                    .set(Some(DialogKind::QuickSaveConfirmation(false)));
                            }
                        },
                    ),
                    settings_toggle_with_action(
                        t!("settings.quick_save_favorites").to_string(),
                        t!("settings.quick_save_favorites_hint").to_string(),
                        move || state.settings.get().receive.quick_save_favorites,
                        move |value| {
                            if !value {
                                state.set_quick_save_favorites(false);
                            } else if state
                                .settings
                                .get_untracked()
                                .quick_save_favorites_confirmed
                            {
                                state.set_quick_save_favorites(true);
                            } else {
                                state
                                    .dialog
                                    .set(Some(DialogKind::QuickSaveConfirmation(true)));
                            }
                        },
                    ),
                    settings_toggle_with_action(
                        t!("settings.ask_before_receiving").to_string(),
                        t!("settings.ask_before_receiving_hint").to_string(),
                        move || state.ask_before_receiving.get(),
                        move |value| state.set_ask_before_receiving(value),
                    ),
                    settings_toggle_with_action(
                        t!("settings.require_pin").to_string(),
                        t!("settings.require_pin_hint").to_string(),
                        move || state.settings.get().receive.require_pin,
                        move |value| {
                            if value {
                                state.dialog.set(Some(DialogKind::PinSetup));
                            } else {
                                state.request_pin_disable();
                            }
                        },
                    ),
                    pin_manage_row(state),
                    receive_folder_row(state),
                    settings_toggle_with_action(
                        t!("settings.auto_finish").to_string(),
                        t!("settings.auto_finish_hint").to_string(),
                        move || state.settings.get().receive.auto_finish,
                        move |value| state.set_auto_finish(value),
                    ),
                    settings_toggle_with_action(
                        t!("settings.receive_history").to_string(),
                        t!("settings.receive_history_hint").to_string(),
                        move || state.settings.get().receive.save_history,
                        move |value| state.set_receive_history(value),
                    ),
                ],
            ))
            .child(settings_group(
                t!("settings.send").to_string(),
                [settings_toggle_with_action(
                    t!("settings.send_history").to_string(),
                    t!("settings.send_history_hint").to_string(),
                    move || state.settings.get().send.save_history,
                    move |value| state.set_send_history(value),
                )],
            ))
            .child(network::settings_group(state))
            .child(dynamic(move || {
                let local = state.discovery.get().local;
                let endpoint = local
                    .port
                    .map(|port| {
                        t!(
                            "settings.local_endpoint",
                            endpoint = local.addresses.join(", "),
                            port = port
                        )
                        .to_string()
                    })
                    .unwrap_or_else(|| t!("settings.local_endpoint_unavailable").to_string());
                view()
                    .gap_3()
                    .p(px(16.0))
                    .rounded(px(24.0))
                    .bg(theme::color(theme::SURFACE))
                    .child(section_heading(
                        t!("settings.local_device").to_string(),
                        None,
                    ))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                text(local.name.clone())
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme::color(theme::TEXT)),
                            )
                            .child(icon_button(
                                Icon::More,
                                t!("dialogs.device_name").to_string(),
                                move || state.open_rename_local_device_dialog(),
                            )),
                    )
                    .child(
                        text(format!("{} · {endpoint}", local.platform))
                            .text_size(px(11.0))
                            .text_color(theme::color(theme::SECONDARY)),
                    )
                    .child(
                        text(if local.visible {
                            t!("settings.visibility_on").to_string()
                        } else {
                            t!("settings.visibility_off").to_string()
                        })
                        .text_size(px(11.0))
                        .text_color(theme::color(theme::SECONDARY)),
                    )
                    .into_element()
            })),
    )
}

fn receive_folder_row(state: AppState) -> AnyElement {
    let label = match state.settings.get().receive.destination {
        crate::services::settings::ReceiveDestination::Default => {
            t!("settings.default_receive_folder").to_string()
        }
        crate::services::settings::ReceiveDestination::DesktopDirectory(path) => {
            path.display().to_string()
        }
        crate::services::settings::ReceiveDestination::AndroidDocumentTree(_) => {
            t!("settings.custom_receive_folder").to_string()
        }
    };
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .px(px(16.0))
        .py(px(14.0))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap_1()
                .child(
                    text(t!("settings.save_to_folder").to_string())
                        .text_size(px(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::color(theme::TEXT)),
                )
                .child(
                    text(label)
                        .number_of_lines(2)
                        .text_size(px(11.0))
                        .text_color(theme::color(theme::SECONDARY)),
                ),
        )
        .child(settings_button(
            t!("settings.choose_folder").to_string(),
            move || {
                spawn(async move {
                    match crate::services::settings::pick_receive_destination().await {
                        Ok(Some(destination)) => state.update_settings(|settings| {
                            settings.receive.destination = destination;
                        }),
                        Ok(None) => {}
                        Err(error) => state
                            .settings_error
                            .set(Some(localized_settings_error(error))),
                    }
                });
            },
        ))
        .into_element()
}

fn pin_manage_row(state: AppState) -> AnyElement {
    when(
        move || state.settings.get().receive.require_pin,
        move || {
            view()
                .flex_row()
                .justify_end()
                .px(px(16.0))
                .pb(px(12.0))
                .child(settings_button(
                    t!("settings.change_pin").to_string(),
                    move || state.request_pin_change(),
                ))
        },
    )
    .into_element()
}

fn settings_button(label: String, action: impl Fn() + 'static) -> AnyElement {
    network::settings_button(label, action)
}

fn discovery_status_label(status: &crate::services::discovery::DiscoveryStatus) -> String {
    match status {
        crate::services::discovery::DiscoveryStatus::Searching => {
            t!("send.searching_devices").to_string()
        }
        crate::services::discovery::DiscoveryStatus::Ready => {
            t!("device.status.online").to_string()
        }
        crate::services::discovery::DiscoveryStatus::Degraded(_)
        | crate::services::discovery::DiscoveryStatus::Failed(_) => {
            t!("send.discovery_error").to_string()
        }
    }
}

fn settings_group<const N: usize>(
    title: impl Into<String>,
    rows: [impl IntoElement; N],
) -> impl IntoElement {
    let title = title.into();
    let mut content = view()
        .gap_1()
        .rounded(px(24.0))
        .bg(theme::color(theme::SURFACE))
        .child(
            view().px(px(16.0)).pt(px(14.0)).child(
                text(title)
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::color(theme::TEXT)),
            ),
        );
    for row in rows {
        content = content.child(row);
    }
    content
}
