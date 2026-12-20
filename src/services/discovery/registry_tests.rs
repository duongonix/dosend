use std::time::{Duration, Instant};

use uuid::Uuid;

use crate::domain::{
    ConnectionCandidate, ConnectivityMethod, Device, DeviceKind, DeviceStatus, TrustState,
};

use super::{Candidate, DiscoveryStatus, MAX_PEERS, PeerRegistry};

fn peer(id: u128, name: &str, fingerprint: [u8; 32], address: &str, latency: u64) -> Device {
    Device {
        id: Uuid::from_u128(id),
        name: name.to_owned(),
        platform: "Windows".to_owned(),
        address: address.to_owned(),
        kind: DeviceKind::Desktop,
        available: true,
        status: DeviceStatus::Online,
        trust: TrustState::Unpaired,
        fingerprint,
        connection_candidates: vec![ConnectionCandidate {
            address: address.to_owned(),
            method: ConnectivityMethod::LocalNetwork,
            verified_latency_ms: latency,
        }],
    }
}

fn candidate(source: &str, id: u128, fingerprint: [u8; 32], address: &str) -> Candidate {
    Candidate {
        fullname: source.to_owned(),
        advertisement: crate::services::discovery::mdns::Advertisement {
            id: Uuid::from_u128(id),
            name: format!("Peer {id}"),
            platform: "Windows".to_owned(),
            kind: DeviceKind::Desktop,
            protocol_major: 1,
            fingerprint,
        },
        endpoints: vec![address.parse().unwrap()],
    }
}

fn snapshot(registry: &PeerRegistry) -> crate::services::discovery::DiscoverySnapshot {
    registry.snapshot(
        DiscoveryStatus::Ready,
        super::LocalDevice {
            id: None,
            name: "Local".into(),
            platform: "Windows".into(),
            port: Some(53318),
            addresses: Vec::new(),
            visible: true,
        },
    )
}

#[test]
fn same_authenticated_device_merges_distinct_providers_and_routes_once() {
    let now = Instant::now();
    let mut registry = PeerRegistry::default();
    let mdns = candidate("peer._dosend._tcp.local.", 1, [1; 32], "192.168.1.10:53318");
    let udp = candidate("udp:1", 1, [1; 32], "192.168.1.11:53318");
    assert!(registry.observe(mdns.clone(), now));
    assert!(registry.observe(udp.clone(), now));
    registry.verified(
        &mdns.fullname,
        peer(1, "Peer 1", [1; 32], "192.168.1.10:53318", 12),
        now,
    );
    registry.verified(
        &udp.fullname,
        peer(1, "Peer 1", [1; 32], "192.168.1.11:53318", 6),
        now,
    );
    let snapshot = snapshot(&registry);
    assert_eq!(snapshot.devices.len(), 1);
    assert_eq!(snapshot.devices[0].connection_candidates.len(), 2);
    assert_eq!(snapshot.devices[0].address, "192.168.1.11:53318");
    assert!(snapshot.device_is_available(Uuid::from_u128(1)));
}

#[test]
fn removing_one_provider_preserves_another_verified_route() {
    let now = Instant::now();
    let mut registry = PeerRegistry::default();
    let mdns = candidate("peer._dosend._tcp.local.", 1, [1; 32], "192.168.1.10:53318");
    let udp = candidate("udp:1", 1, [1; 32], "192.168.1.11:53318");
    registry.observe(mdns.clone(), now);
    registry.observe(udp.clone(), now);
    registry.verified(
        &mdns.fullname,
        peer(1, "Peer 1", [1; 32], "192.168.1.10:53318", 12),
        now,
    );
    registry.verified(
        &udp.fullname,
        peer(1, "Peer 1", [1; 32], "192.168.1.11:53318", 6),
        now,
    );
    registry.remove_service(&mdns.fullname, now + Duration::from_secs(1));
    let devices = snapshot(&registry).devices;
    assert_eq!(devices.len(), 1);
    assert!(devices[0].available);
    assert_eq!(devices[0].connection_candidates.len(), 1);
    assert_eq!(devices[0].address, "192.168.1.11:53318");
}

#[test]
fn identity_conflicts_disable_routes_instead_of_merging() {
    let now = Instant::now();
    let mut registry = PeerRegistry::default();
    assert!(registry.verified_manual(
        "manual:1".to_owned(),
        peer(1, "Peer 1", [1; 32], "192.168.1.10:53318", 8),
        now,
    ));
    assert!(!registry.verified_manual(
        "manual:2".to_owned(),
        peer(1, "Peer 1", [2; 32], "192.168.1.20:53318", 5),
        now,
    ));
    let snapshot = snapshot(&registry);
    assert_eq!(snapshot.devices.len(), 1);
    assert_eq!(snapshot.devices[0].status, DeviceStatus::Conflict);
    assert!(snapshot.devices[0].connection_candidates.is_empty());
    assert!(!snapshot.device_is_available(Uuid::from_u128(1)));
}

#[test]
fn identical_names_with_different_ids_remain_separate_devices() {
    let now = Instant::now();
    let mut registry = PeerRegistry::default();
    for (id, ip) in [(1, "192.168.1.10:53318"), (2, "192.168.1.11:53318")] {
        assert!(registry.verified_manual(
            format!("manual:{id}"),
            peer(id, "Shared display name", [id as u8; 32], ip, 5),
            now,
        ));
    }
    let devices = snapshot(&registry).devices;
    assert_eq!(devices.len(), 2);
    assert_ne!(devices[0].id, devices[1].id);
    assert!(
        devices
            .iter()
            .all(|device| device.name == "Shared display name")
    );
}

#[test]
fn unverified_advertised_routes_are_never_selectable() {
    let now = Instant::now();
    let mut registry = PeerRegistry::default();
    assert!(registry.observe(
        candidate("peer._dosend._tcp.local.", 1, [1; 32], "192.168.1.10:53318"),
        now,
    ));
    let devices = snapshot(&registry).devices;
    assert_eq!(devices.len(), 1);
    assert!(!devices[0].available);
    assert!(devices[0].connection_candidates.is_empty());
    assert_eq!(devices[0].status, DeviceStatus::Verifying);
}

#[test]
fn expired_manual_candidate_is_removed_after_retention() {
    let start = Instant::now();
    let mut registry = PeerRegistry::default();
    assert!(registry.verified_manual(
        "manual:1".to_owned(),
        peer(1, "Peer 1", [1; 32], "192.168.1.10:53318", 8),
        start,
    ));
    assert!(registry.prune(start + Duration::from_secs(31)));
    assert!(registry.peers.is_empty());
    assert_eq!(MAX_PEERS, 256);
}
