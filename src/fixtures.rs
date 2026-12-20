//! Deterministic presentation data. Device fixtures are available only in tests.
#[cfg(debug_assertions)]
pub mod transfer_preview;

#[cfg(test)]
use crate::domain::{Device, DeviceKind};
use crate::domain::{FileKind, Transfer, TransferDirection};

#[cfg(test)]
pub fn devices() -> Vec<Device> {
    [
        (
            1,
            "Redmi Note 13",
            "Android",
            "192.168.1.23",
            DeviceKind::Phone,
        ),
        (
            2,
            "Duong's PC",
            "Windows",
            "192.168.1.10",
            DeviceKind::Desktop,
        ),
        (3, "Tablet", "Android", "192.168.1.35", DeviceKind::Tablet),
    ]
    .into_iter()
    .map(|(id, name, platform, address, kind)| Device {
        id: uuid::Uuid::from_u128(id),
        name: name.to_owned(),
        platform: platform.to_owned(),
        address: address.to_owned(),
        kind,
        available: true,
        status: crate::domain::DeviceStatus::Online,
        trust: crate::domain::TrustState::Unpaired,
        connection_candidates: Vec::new(),
        fingerprint: [0; 32],
    })
    .collect()
}

pub const TRANSFERS: &[Transfer] = &[
    Transfer {
        id: 1,
        filename: "video_edit_project.zip",
        group_count: None,
        kind: FileKind::Archive,
        direction: TransferDirection::Sending,
        peer: "Redmi Note 13",
        size: "3.2 GB",
        speed: "62.4 MB/s",
        progress: 64,
        remaining_seconds: 19,
    },
    Transfer {
        id: 2,
        filename: "IMG_4287–4350.jpg",
        group_count: Some(64),
        kind: FileKind::Image,
        direction: TransferDirection::Receiving,
        peer: "Tablet",
        size: "512 MB",
        speed: "38.1 MB/s",
        progress: 42,
        remaining_seconds: 8,
    },
];
