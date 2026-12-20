use crate::{
    app::{AppState, DeviceListTab},
    domain::{Device, DeviceStatus, TrustState},
};
use nsh_core::prelude::*;
use rust_i18n::t;

use super::filter_chip;

pub fn device_filter_tabs(state: AppState) -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .child(filter_chip(
            t!("devices.tab_recent").to_string(),
            state.device_list_tab.get() == DeviceListTab::Recent,
            move || state.device_list_tab.set(DeviceListTab::Recent),
        ))
        .child(filter_chip(
            t!("devices.tab_connected").to_string(),
            state.device_list_tab.get() == DeviceListTab::Connected,
            move || state.device_list_tab.set(DeviceListTab::Connected),
        ))
        .child(filter_chip(
            t!("devices.tab_favorites").to_string(),
            state.device_list_tab.get() == DeviceListTab::Favorites,
            move || state.device_list_tab.set(DeviceListTab::Favorites),
        ))
        .child(filter_chip(
            t!("devices.tab_friends").to_string(),
            state.device_list_tab.get() == DeviceListTab::Friends,
            move || state.device_list_tab.set(DeviceListTab::Friends),
        ))
}

pub fn devices_for_tab(state: AppState, tab: DeviceListTab) -> Vec<Device> {
    let discovery = state.discovery.get();
    let connected = state.connected_devices.get();
    match tab {
        DeviceListTab::Recent => discovery
            .devices
            .into_iter()
            .filter(|device| !connected.iter().any(|peer| peer.id == device.id))
            .collect(),
        DeviceListTab::Connected => connected,
        DeviceListTab::Friends => state.internet_friends.get(),
        DeviceListTab::Favorites => {
            let mut known = discovery.devices;
            for peer in connected {
                if !known.iter().any(|device| device.id == peer.id) {
                    known.push(peer);
                }
            }
            for peer in state.internet_friends.get() {
                if !known.iter().any(|device| device.id == peer.id) {
                    known.push(peer);
                }
            }
            let favorites = state.settings.get().favorites;
            favorites
                .into_iter()
                .filter_map(|favorite| {
                    let current = known.iter().find(|device| {
                        device.id == favorite.device_id
                            && device.fingerprint == favorite.certificate_fingerprint
                    });
                    current.cloned().or_else(|| {
                        let identity_changed = known.iter().any(|device| {
                            device.id == favorite.device_id
                                && device.fingerprint != favorite.certificate_fingerprint
                        });
                        Some(Device {
                            id: favorite.device_id,
                            name: if favorite.name.is_empty() {
                                t!("devices.unknown_name").to_string()
                            } else {
                                favorite.name
                            },
                            platform: favorite.platform,
                            address: String::new(),
                            kind: favorite.kind,
                            available: false,
                            status: if identity_changed {
                                DeviceStatus::Conflict
                            } else {
                                DeviceStatus::Offline
                            },
                            trust: TrustState::Unpaired,
                            fingerprint: favorite.certificate_fingerprint,
                            connection_candidates: Vec::new(),
                        })
                    })
                })
                .collect()
        }
    }
}

pub fn device_is_selectable(state: AppState, id: uuid::Uuid, fingerprint: [u8; 32]) -> bool {
    let nearby = state.discovery.with(|snapshot| {
        !matches!(
            snapshot.status,
            crate::services::discovery::DiscoveryStatus::Failed(_)
        ) && snapshot.devices.iter().any(|device| {
            device.id == id
                && device.fingerprint == fingerprint
                && device.available
                && device.status == DeviceStatus::Online
        })
    });
    nearby
        || state.internet_friends.with(|friends| {
            friends.iter().any(|device| {
                device.id == id
                    && device.fingerprint == fingerprint
                    && device.available
                    && device.connection_candidates.iter().any(|candidate| {
                        candidate.method == crate::domain::ConnectivityMethod::Internet
                    })
            })
        })
}
