use crate::{
    app::{AppState, DeviceListTab},
    domain::{Device, DeviceStatus},
    ui::{
        icons::{Icon, icon},
        theme,
    },
};
use nsh_base::button;
use nsh_core::prelude::*;
use rust_i18n::t;
use uuid::Uuid;

pub(super) fn body(
    state: AppState,
    id: Uuid,
    fingerprint: [u8; 32],
    action_owner: Owner,
) -> AnyElement {
    dynamic(move || body_content(state, id, fingerprint, action_owner)).into_element()
}

fn body_content(
    state: AppState,
    id: Uuid,
    fingerprint: [u8; 32],
    action_owner: Owner,
) -> AnyElement {
    let device = find_device(state, id, fingerprint);
    let available = device
        .as_ref()
        .is_some_and(|device| device.available && device.status != DeviceStatus::Conflict);
    let is_friend = state
        .internet_friends
        .with(|friends| friends.iter().any(|friend| friend.id == id));
    let (name, platform, address, status) = device.map_or_else(
        || {
            (
                t!("devices.unknown_name").to_string(),
                String::new(),
                String::new(),
                t!("device.status.offline").to_string(),
            )
        },
        |device| {
            (
                device.name,
                device.platform,
                device.address,
                status_message(device.status),
            )
        },
    );
    let mut content = view()
        .gap_2()
        .child(text(name).text_color(theme::color(theme::TEXT)))
        .child(
            text(if address.is_empty() {
                platform.clone()
            } else {
                format!("{platform} · {address}")
            })
            .text_color(theme::color(theme::SECONDARY)),
        )
        .child(text(status).text_color(theme::color(theme::SECONDARY)))
        .child(
            text(format!("SHA-256\n{}", fingerprint_hex(&fingerprint)))
                .text_size(px(11.0))
                .text_color(theme::color(theme::MUTED)),
        )
        .child(dynamic(move || {
            favorite_button(state, id, fingerprint, available)
        }));
    if let Some(device_id) = state.friend_device_ids.with(|ids| ids.get(&id).cloned()) {
        content = content.child(
            text(t!("devices.friend_device_id", device_id = device_id).to_string())
                .text_size(px(11.0))
                .text_color(theme::color(theme::SECONDARY)),
        );
    }
    if is_friend {
        let remove_owner = action_owner;
        let block_owner = action_owner;
        content = content.child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .child(friend_action(
                    state,
                    t!("devices.remove_friend").to_string(),
                    move || remove_owner.run(|| state.remove_internet_friend(id)),
                ))
                .child(friend_action(
                    state,
                    t!("devices.block_device").to_string(),
                    move || block_owner.run(|| state.block_internet_device(id)),
                )),
        );
    }
    content.into_element()
}

fn find_device(state: AppState, id: Uuid, fingerprint: [u8; 32]) -> Option<Device> {
    state
        .discovery
        .get()
        .devices
        .into_iter()
        .chain(state.connected_devices.get())
        .chain(state.internet_friends.get())
        .find(|device| device.id == id && device.fingerprint == fingerprint)
        .or_else(|| {
            crate::ui::components::devices_for_tab(state, DeviceListTab::Favorites)
                .into_iter()
                .find(|device| device.id == id && device.fingerprint == fingerprint)
        })
}

fn favorite_button(
    state: AppState,
    id: Uuid,
    fingerprint: [u8; 32],
    available: bool,
) -> AnyElement {
    let favorite = state.is_favorite(id, &fingerprint);
    let label = t!(if favorite {
        "devices.remove_favorite"
    } else {
        "devices.add_favorite"
    })
    .to_string();
    let target = find_device(state, id, fingerprint);
    let is_friend = state
        .internet_friends
        .with(|friends| friends.iter().any(|friend| friend.id == id));
    button()
        .flex_row()
        .items_center()
        .justify_center()
        .gap_2()
        .px(px(14.0))
        .py(px(10.0))
        .rounded_full()
        .bg(theme::color(theme::SURFACE))
        .hover(|style| style.bg(theme::color(theme::SURFACE_HOVER)))
        .disabled(!favorite && !available && !is_friend)
        .accessibility_label(label.clone())
        .on_press(move || {
            if let Some(device) = target.as_ref() {
                state.toggle_favorite(device.clone());
            }
        })
        .child(icon(
            Icon::Star,
            16.0,
            if favorite {
                theme::PINK
            } else {
                theme::SECONDARY
            },
        ))
        .child(
            text(label)
                .text_size(px(12.0))
                .text_color(theme::color(theme::TEXT)),
        )
        .into_element()
}

fn friend_action(state: AppState, label: String, action: impl Fn() + 'static) -> AnyElement {
    button()
        .flex_shrink_0()
        .px(px(12.0))
        .py(px(9.0))
        .rounded_full()
        .bg(theme::color(theme::SURFACE))
        .hover(|style| style.bg(theme::color(theme::SURFACE_HOVER)))
        .disabled(move || state.friend_action_busy.get())
        .accessibility_label(label.clone())
        .on_press(action)
        .child(
            text(label)
                .text_size(px(11.0))
                .text_color(theme::color(theme::TEXT)),
        )
        .into_element()
}

fn status_message(status: DeviceStatus) -> String {
    match status {
        DeviceStatus::Verifying => t!("device.status.verifying").to_string(),
        DeviceStatus::Online => t!("device.status.online").to_string(),
        DeviceStatus::Unreachable | DeviceStatus::Offline => {
            t!("device.status.offline").to_string()
        }
        DeviceStatus::Incompatible => t!("device.status.incompatible").to_string(),
        DeviceStatus::Conflict => t!("device.status.conflict").to_string(),
    }
}

fn fingerprint_hex(fingerprint: &[u8; 32]) -> String {
    fingerprint
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join("")
}
