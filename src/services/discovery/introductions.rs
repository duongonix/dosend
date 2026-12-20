//! Reciprocal endpoint introduction after a successful TLS probe, independent of multicast.
use super::{
    identity::{self, LocalIdentity},
    mdns::{Advertisement, Candidate},
    server::LocalEndpoint,
};
use crate::{domain::Device, services::requests::client};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, SocketAddr};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Introduction {
    pub advertisement: Advertisement,
    pub port: u16,
    pub addresses: Vec<IpAddr>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct IntroductionAck {
    pub device_id: Uuid,
}

impl Introduction {
    pub fn local(identity: &LocalIdentity, endpoint: &LocalEndpoint) -> Self {
        Self {
            advertisement: Advertisement {
                id: identity.id,
                name: identity.name.clone(),
                platform: identity.platform.into(),
                kind: identity.kind,
                protocol_major: 1,
                fingerprint: identity.fingerprint,
            },
            port: endpoint.port,
            addresses: endpoint
                .addresses
                .iter()
                .map(SocketAddr::ip)
                .filter(|address| !matches!(address, IpAddr::V6(ip) if ip.is_unicast_link_local()))
                .take(8)
                .collect(),
        }
    }

    pub fn candidate(self, local: Uuid) -> Option<Candidate> {
        let ad = &self.advertisement;
        if ad.id.is_nil()
            || ad.id == local
            || ad.protocol_major != 1
            || ad.fingerprint == [0; 32]
            || !identity::valid_device_name(&ad.name)
            || ad.platform.len() > 32
            || ad.platform.trim().is_empty()
            || ad.platform.chars().any(char::is_control)
            || self.addresses.is_empty()
            || self.addresses.len() > 8
        {
            return None;
        }
        let endpoints = self
            .addresses
            .iter()
            .map(|ip| super::manual::validate_manual_endpoint(&ip.to_string(), self.port, &[]))
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        Some(Candidate {
            fullname: format!("introduction:{}", ad.id),
            advertisement: self.advertisement,
            endpoints,
        })
    }
}

pub(super) fn send(peer: &Device, introduction: &Introduction) {
    if let Ok(body) = serde_json::to_vec(introduction) {
        // First direction already passed pin/UUID validation; the receiver still verifies back.
        let _: Result<IntroductionAck, _> = client::post(peer, "/v1/discovery/introduce", &body);
    }
}
