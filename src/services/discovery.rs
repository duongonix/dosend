#[cfg(target_os = "android")]
mod android_radio;

#[cfg(target_os = "android")]
pub(crate) async fn request_local_network_permission_from_settings() -> Result<bool, String> {
    android_radio::request_local_network_permission_from_settings().await
}
pub mod ble;
mod controller;
mod deadline;
#[cfg(debug_assertions)]
mod development;
#[cfg(test)]
mod device_runtime_tests;
#[cfg(all(test, debug_assertions))]
mod handshake_tests;
pub(crate) mod ice;
pub mod identity;
mod interfaces;
mod introductions;
mod manual;
mod mdns;
#[cfg(target_os = "android")]
mod multicast;
mod probe;
pub mod qr;
pub(crate) mod quic;
mod quic_socket;
mod registry;
#[cfg(all(test, debug_assertions))]
mod route_tests;
mod server;
mod stun;
#[cfg(any(test, debug_assertions))]
#[doc(hidden)]
pub mod test_support;
pub(crate) mod tls;
mod udp;
pub mod webrtc;
#[cfg(target_os = "windows")]
mod windows_ble;
#[cfg(target_os = "windows")]
mod windows_wifi_direct;

use std::sync::atomic::{AtomicU64, Ordering};
use uuid::Uuid;

static NETWORK_GENERATION: AtomicU64 = AtomicU64::new(0);

pub(crate) fn network_generation() -> u64 {
    NETWORK_GENERATION.load(Ordering::Acquire)
}

pub(crate) fn mark_network_changed() -> u64 {
    let generation = NETWORK_GENERATION
        .fetch_add(1, Ordering::AcqRel)
        .saturating_add(1);
    quic::clear_all_ice();
    generation
}

use crate::domain::Device;
#[cfg(debug_assertions)]
use crate::domain::{DeviceKind, DeviceStatus, TrustState};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiscoveryStatus {
    Searching,
    Ready,
    Degraded(String),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalDevice {
    pub id: Option<Uuid>,
    pub name: String,
    pub platform: String,
    pub port: Option<u16>,
    pub addresses: Vec<String>,
    pub visible: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoverySnapshot {
    pub devices: Vec<Device>,
    pub status: DiscoveryStatus,
    pub preview: bool,
    pub local: LocalDevice,
}

impl DiscoverySnapshot {
    pub fn device_is_available(&self, id: Uuid) -> bool {
        // Scanning for new peers does not invalidate an already verified endpoint.
        !matches!(self.status, DiscoveryStatus::Failed(_))
            && self.devices.iter().any(|device| {
                device.id == id
                    && device.available
                    && device.status == crate::domain::DeviceStatus::Online
            })
    }
}

pub fn empty_snapshot(name: &str) -> DiscoverySnapshot {
    DiscoverySnapshot {
        devices: Vec::new(),
        status: DiscoveryStatus::Searching,
        preview: false,
        local: LocalDevice {
            id: None,
            name: name.to_owned(),
            platform: current_platform().to_owned(),
            port: None,
            addresses: Vec::new(),
            visible: true,
        },
    }
}

/// Explicit debug-only data used by the send confirmation preview example.
#[cfg(debug_assertions)]
pub fn prototype_snapshot() -> DiscoverySnapshot {
    let local = empty_snapshot("This device").local;
    let devices = [
        (
            1,
            "Redmi Note 13",
            "Android",
            "192.168.1.23:53318",
            DeviceKind::Phone,
        ),
        (
            2,
            "Windows PC",
            "Windows",
            "192.168.1.10:53318",
            DeviceKind::Desktop,
        ),
        (
            3,
            "Tablet",
            "Android",
            "192.168.1.35:53318",
            DeviceKind::Tablet,
        ),
    ]
    .into_iter()
    .map(|(id, name, platform, address, kind)| Device {
        id: Uuid::from_u128(id),
        name: name.to_owned(),
        platform: platform.to_owned(),
        address: address.to_owned(),
        kind,
        available: true,
        status: DeviceStatus::Online,
        trust: TrustState::Unpaired,
        connection_candidates: Vec::new(),
        fingerprint: [0; 32],
    })
    .collect();
    DiscoverySnapshot {
        devices,
        status: DiscoveryStatus::Ready,
        preview: true,
        local,
    }
}

pub fn install(state: crate::app::AppState) {
    controller::install(state);
}

pub(crate) fn current_platform() -> &'static str {
    if cfg!(target_os = "windows") {
        "Windows"
    } else if cfg!(target_os = "android") {
        "Android"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else if cfg!(target_os = "ios") {
        "iOS"
    } else if cfg!(target_os = "linux") {
        "Linux"
    } else {
        "Unknown"
    }
}

#[cfg(test)]
mod availability_tests {
    #[test]
    fn scanning_preserves_only_verified_online_recipients() {
        let mut snapshot = super::empty_snapshot("Local");
        snapshot.devices = crate::fixtures::devices();
        let id = snapshot.devices[0].id;
        assert!(snapshot.device_is_available(id));
        for status in [
            crate::domain::DeviceStatus::Verifying,
            crate::domain::DeviceStatus::Offline,
            crate::domain::DeviceStatus::Unreachable,
            crate::domain::DeviceStatus::Incompatible,
            crate::domain::DeviceStatus::Conflict,
        ] {
            snapshot.devices[0].status = status;
            assert!(!snapshot.device_is_available(id));
        }
        snapshot.devices[0].status = crate::domain::DeviceStatus::Online;
        snapshot.devices[0].available = false;
        assert!(!snapshot.device_is_available(id));
    }

    #[test]
    fn verified_manual_peers_remain_usable_when_multicast_is_degraded() {
        let mut snapshot = super::empty_snapshot("Local");
        snapshot.devices = crate::fixtures::devices();
        let id = snapshot.devices[0].id;
        snapshot.status = super::DiscoveryStatus::Degraded("mdns_unavailable".into());
        assert!(snapshot.device_is_available(id));
        snapshot.devices[0].status = crate::domain::DeviceStatus::Conflict;
        assert!(!snapshot.device_is_available(id));
    }
}
