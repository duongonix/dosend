//! Shared domain models for discovered devices and transfer history.

use uuid::Uuid;

pub mod request;
pub mod send;
pub mod transfer;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceKind {
    Phone,
    Desktop,
    Laptop,
    Tablet,
    #[default]
    Unknown,
}

impl DeviceKind {
    pub fn from_platform(platform: &str) -> Self {
        match platform.to_ascii_lowercase().as_str() {
            "android" | "ios" => Self::Phone,
            "windows" | "macos" | "linux" => Self::Desktop,
            _ => Self::Unknown,
        }
    }
}

#[cfg(test)]
mod device_kind_tests {
    use super::DeviceKind;

    #[test]
    fn platforms_select_the_matching_icon_kind() {
        for platform in ["Android", "iOS"] {
            assert_eq!(DeviceKind::from_platform(platform), DeviceKind::Phone);
        }
        for platform in ["Windows", "macOS", "Linux"] {
            assert_eq!(DeviceKind::from_platform(platform), DeviceKind::Desktop);
        }
        assert_eq!(DeviceKind::from_platform(""), DeviceKind::Unknown);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceStatus {
    Verifying,
    Online,
    Unreachable,
    Incompatible,
    Conflict,
    Offline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustState {
    Unpaired,
    Trusted,
    IdentityChanged,
}

/// A TLS-verified direct IP route to a Dosend peer.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ConnectionCandidate {
    pub address: String,
    pub method: ConnectivityMethod,
    /// Time spent completing the bounded, pinned TLS identity probe.
    pub verified_latency_ms: u64,
}

/// Connectivity is intentionally distinct from TCP/TLS or QUIC transport.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectivityMethod {
    LocalNetwork,
    Internet,
    WifiDirect,
    Ethernet,
    Hotspot,
    UsbNetwork,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Device {
    pub id: Uuid,
    pub name: String,
    pub platform: String,
    pub address: String,
    pub kind: DeviceKind,
    pub available: bool,
    pub status: DeviceStatus,
    pub trust: TrustState,
    pub fingerprint: [u8; 32],
    #[serde(default)]
    pub connection_candidates: Vec<ConnectionCandidate>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferDirection {
    Sending,
    Receiving,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    Archive,
    Image,
    Pdf,
    Document,
    Video,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transfer {
    pub id: u8,
    pub filename: &'static str,
    pub group_count: Option<u8>,
    pub kind: FileKind,
    pub direction: TransferDirection,
    pub peer: &'static str,
    pub size: &'static str,
    pub speed: &'static str,
    pub progress: u8,
    pub remaining_seconds: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferResult {
    Completed,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HistoryRecord {
    pub request_id: Uuid,
    pub file_id: u64,
    pub filename: String,
    pub peer: String,
    pub direction: TransferDirection,
    pub size_bytes: Option<u64>,
    pub timestamp_ms: i64,
    pub kind: FileKind,
    pub result: TransferResult,
}
