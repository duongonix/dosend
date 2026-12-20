//! Bounded metadata inbox shared by the existing HTTPS endpoint and the app event listener.
pub mod acceptance;
pub mod client;
pub mod http;
mod registry;
pub use registry::Inbox;

use crate::domain::request::TransferRequest;
use crate::domain::{Device, send::SelectedItem};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attempt {
    pub request: TransferRequest,
    pub device: Device,
    pub sources: Vec<SelectedItem>,
    pub save_history: bool,
    pub require_quic: bool,
}

impl Attempt {
    pub fn transfer_preference(&self) -> Option<crate::services::transport::TransportPreference> {
        use crate::services::transport::TransportPreference;
        if !self.require_quic {
            return None;
        }
        let internet = self.device.connection_candidates.iter().any(|candidate| {
            candidate.address == self.device.address
                && candidate.method == crate::domain::ConnectivityMethod::Internet
        });
        // LAN P2P can use authenticated TCP when the peer cannot use QUIC.
        Some(if internet {
            TransportPreference::Quic
        } else {
            TransportPreference::Automatic
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IncomingRequest {
    pub request: TransferRequest,
    pub state: crate::domain::request::RequestState,
    pub receive_destination: crate::services::settings::ReceiveDestination,
    pub sender_fingerprint: [u8; 32],
    pub pin_verified: bool,
    /// True when the authenticated direct request replaced a Cloudflare preview token.
    pub preview_replaced: bool,
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_millis().min(u64::MAX as u128) as u64)
        .unwrap_or_default()
}
