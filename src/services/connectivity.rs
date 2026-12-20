//! Bounded selection of TLS-verified local routes; transport choice stays in `transport`.
use std::collections::HashSet;

use crate::domain::{ConnectionCandidate, Device};

const MAX_CANDIDATES: usize = 8;

/// Returns usable candidates ordered by their latest real identity-probe latency.
pub(crate) fn ranked_candidates(device: &Device) -> Vec<ConnectionCandidate> {
    let mut candidates = device
        .connection_candidates
        .iter()
        .filter(|candidate| {
            candidate
                .address
                .parse::<std::net::SocketAddr>()
                .is_ok_and(|address| address.port() != 0)
        })
        .cloned()
        .collect::<Vec<_>>();
    candidates.sort_by(|left, right| {
        (left.address != device.address)
            .cmp(&(right.address != device.address))
            .then_with(|| left.verified_latency_ms.cmp(&right.verified_latency_ms))
            .then_with(|| left.address.cmp(&right.address))
    });
    let mut seen = HashSet::new();
    candidates.retain(|candidate| seen.insert((candidate.address.clone(), candidate.method)));
    let has_primary_route = candidates
        .iter()
        .any(|candidate| candidate.address == device.address);
    if let Ok(address) = device.address.parse::<std::net::SocketAddr>()
        && address.port() > 0
        && !has_primary_route
    {
        candidates.push(ConnectionCandidate {
            address: device.address.clone(),
            method: crate::domain::ConnectivityMethod::LocalNetwork,
            verified_latency_ms: u64::MAX,
        });
    }
    candidates.truncate(MAX_CANDIDATES);
    candidates
}

/// Picks the highest-ranked route that has not failed in this bounded attempt cycle.
pub(crate) fn next_candidate(
    device: &Device,
    failed: &HashSet<String>,
) -> Option<ConnectionCandidate> {
    ranked_candidates(device)
        .into_iter()
        .find(|candidate| !failed.contains(&candidate.address))
}

#[cfg(test)]
mod tests {
    use crate::domain::{
        ConnectionCandidate, ConnectivityMethod, Device, DeviceKind, DeviceStatus, TrustState,
    };

    use super::{next_candidate, ranked_candidates};

    fn device() -> Device {
        Device {
            id: uuid::Uuid::from_u128(1),
            name: "Peer".into(),
            platform: "Windows".into(),
            address: "192.168.1.10:53318".into(),
            kind: DeviceKind::Desktop,
            available: true,
            status: DeviceStatus::Online,
            trust: TrustState::Unpaired,
            fingerprint: [1; 32],
            connection_candidates: vec![
                ConnectionCandidate {
                    address: "192.168.1.11:53318".into(),
                    method: ConnectivityMethod::LocalNetwork,
                    verified_latency_ms: 20,
                },
                ConnectionCandidate {
                    address: "192.168.1.10:53318".into(),
                    method: ConnectivityMethod::LocalNetwork,
                    verified_latency_ms: 8,
                },
            ],
        }
    }

    #[test]
    fn ranking_uses_verified_latency_deduplicates_and_excludes_invalid_ports() {
        let mut device = device();
        device.connection_candidates.push(ConnectionCandidate {
            address: "192.168.1.12:0".into(),
            method: ConnectivityMethod::LocalNetwork,
            verified_latency_ms: 1,
        });
        let ranked = ranked_candidates(&device);
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].address, "192.168.1.10:53318");
        assert_eq!(ranked[1].address, "192.168.1.11:53318");
    }

    #[test]
    fn failed_candidate_is_skipped_until_the_bounded_cycle_restarts() {
        let device = device();
        let failed = std::collections::HashSet::from(["192.168.1.10:53318".to_owned()]);
        assert_eq!(
            next_candidate(&device, &failed).map(|candidate| candidate.address),
            Some("192.168.1.11:53318".to_owned())
        );
    }

    #[test]
    fn route_method_is_not_collapsed_when_endpoint_strings_match() {
        let mut device = device();
        device.connection_candidates.push(ConnectionCandidate {
            address: "192.168.1.10:53318".into(),
            method: ConnectivityMethod::WifiDirect,
            verified_latency_ms: 8,
        });

        let routes = ranked_candidates(&device);
        assert_eq!(routes.len(), 3);
        assert!(routes.iter().any(|route| {
            route.address == "192.168.1.10:53318" && route.method == ConnectivityMethod::WifiDirect
        }));
        assert!(routes.iter().any(|route| {
            route.address == "192.168.1.10:53318"
                && route.method == ConnectivityMethod::LocalNetwork
        }));
    }
}
