//! Authenticated transport capability exchange and conservative selection policy.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const CAPABILITY_VERSION: u16 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TransportKind {
    TcpTls,
    Quic,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TransportPreference {
    #[default]
    Automatic,
    TcpTls,
    Quic,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransportCapabilities {
    pub version: u16,
    pub device_id: Uuid,
    pub tcp_port: u16,
    pub quic_port: Option<u16>,
    pub transports: Vec<TransportKind>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NegotiationError {
    InvalidCapabilities,
    NoCommonTransport,
    ForcedTransportUnavailable,
}

impl TransportCapabilities {
    pub fn validate_for(&self, device_id: Uuid, tcp_port: u16) -> Result<(), NegotiationError> {
        self.validate_for_route(device_id, Some(tcp_port))
    }

    pub fn validate_for_route(
        &self,
        device_id: Uuid,
        expected_tcp_port: Option<u16>,
    ) -> Result<(), NegotiationError> {
        let mut unique = std::collections::HashSet::new();
        if self.version != CAPABILITY_VERSION
            || self.device_id != device_id
            || self.tcp_port == 0
            || expected_tcp_port.is_some_and(|port| self.tcp_port != port)
            || self.transports.is_empty()
            || self.transports.len() > 2
            || self
                .transports
                .iter()
                .any(|transport| !unique.insert(*transport))
            || !self.transports.contains(&TransportKind::TcpTls)
            || self.quic_port == Some(0)
            || self.transports.contains(&TransportKind::Quic)
                != self.quic_port.is_some_and(|port| port != 0)
        {
            return Err(NegotiationError::InvalidCapabilities);
        }
        Ok(())
    }
}

pub fn select_transport(
    preference: TransportPreference,
    local: &[TransportKind],
    remote: &[TransportKind],
) -> Result<TransportKind, NegotiationError> {
    let supports = |transport| local.contains(&transport) && remote.contains(&transport);
    match preference {
        TransportPreference::Automatic if supports(TransportKind::Quic) => Ok(TransportKind::Quic),
        TransportPreference::Automatic if supports(TransportKind::TcpTls) => {
            Ok(TransportKind::TcpTls)
        }
        TransportPreference::Automatic => Err(NegotiationError::NoCommonTransport),
        TransportPreference::TcpTls if supports(TransportKind::TcpTls) => Ok(TransportKind::TcpTls),
        TransportPreference::Quic if supports(TransportKind::Quic) => Ok(TransportKind::Quic),
        TransportPreference::TcpTls | TransportPreference::Quic => {
            Err(NegotiationError::ForcedTransportUnavailable)
        }
    }
}

pub(crate) fn capability_response(
    device_id: Uuid,
    tcp_port: u16,
    quic_port: Option<u16>,
) -> Result<Vec<u8>, String> {
    let mut transports = vec![TransportKind::TcpTls];
    if quic_port.is_some_and(|port| port != 0) {
        transports.push(TransportKind::Quic);
    }
    let capabilities = TransportCapabilities {
        version: CAPABILITY_VERSION,
        device_id,
        tcp_port,
        quic_port,
        transports,
    };
    let body = serde_json::to_vec(&capabilities).map_err(|error| error.to_string())?;
    Ok(crate::services::requests::http::response("200 OK", &body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_prefers_quic_only_when_both_peers_support_it() {
        let local = [TransportKind::TcpTls, TransportKind::Quic];
        let both = [TransportKind::TcpTls, TransportKind::Quic];
        let legacy = [TransportKind::TcpTls];
        assert_eq!(
            select_transport(TransportPreference::Automatic, &local, &both),
            Ok(TransportKind::Quic)
        );
        assert_eq!(
            select_transport(TransportPreference::Automatic, &local, &legacy),
            Ok(TransportKind::TcpTls)
        );
    }

    #[test]
    fn explicit_preferences_fail_instead_of_silently_downgrading() {
        let tcp_only = [TransportKind::TcpTls];
        assert_eq!(
            select_transport(TransportPreference::Quic, &tcp_only, &tcp_only),
            Err(NegotiationError::ForcedTransportUnavailable)
        );
        assert_eq!(
            select_transport(TransportPreference::TcpTls, &tcp_only, &tcp_only),
            Ok(TransportKind::TcpTls)
        );
    }

    #[test]
    fn capability_snapshot_is_bound_to_peer_and_actual_tcp_port() {
        let id = Uuid::new_v4();
        let capabilities = TransportCapabilities {
            version: CAPABILITY_VERSION,
            device_id: id,
            tcp_port: 53_318,
            quic_port: None,
            transports: vec![TransportKind::TcpTls],
        };
        assert_eq!(capabilities.validate_for(id, 53_318), Ok(()));
        assert_eq!(
            capabilities.validate_for(Uuid::new_v4(), 53_318),
            Err(NegotiationError::InvalidCapabilities)
        );
        assert_eq!(
            capabilities.validate_for(id, 53_319),
            Err(NegotiationError::InvalidCapabilities)
        );
    }

    #[test]
    fn quic_cannot_be_advertised_without_an_actual_bound_port() {
        let id = Uuid::new_v4();
        let capabilities = TransportCapabilities {
            version: CAPABILITY_VERSION,
            device_id: id,
            tcp_port: 53_318,
            quic_port: None,
            transports: vec![TransportKind::TcpTls, TransportKind::Quic],
        };
        assert_eq!(
            capabilities.validate_for(id, 53_318),
            Err(NegotiationError::InvalidCapabilities)
        );
    }

    #[test]
    fn zero_port_is_invalid_even_when_quic_is_not_advertised() {
        let id = Uuid::new_v4();
        let capabilities = TransportCapabilities {
            version: CAPABILITY_VERSION,
            device_id: id,
            tcp_port: 53_318,
            quic_port: Some(0),
            transports: vec![TransportKind::TcpTls],
        };
        assert_eq!(
            capabilities.validate_for(id, 53_318),
            Err(NegotiationError::InvalidCapabilities)
        );
    }
}
