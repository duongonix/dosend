use super::{
    DiscoveryStatus, development, empty_snapshot,
    mdns::{Advertisement, Candidate},
    probe,
    registry::PeerRegistry,
    test_support::Peer,
    tls::ProbeError,
};
use crate::{
    domain::{
        request::{AckStatus, TransferRequest},
        send::{MetadataState, SelectedItem, SendDraft},
    },
    services::requests::{client, now_ms},
};
use std::time::{Duration, Instant};
use uuid::Uuid;

fn advertised(peer: &Peer) -> Candidate {
    Candidate {
        fullname: format!("{}._dosend._tcp.local.", peer.device.id),
        advertisement: Advertisement {
            id: peer.device.id,
            name: peer.device.name.clone(),
            platform: peer.device.platform.clone(),
            kind: peer.device.kind,
            protocol_major: 1,
            fingerprint: peer.device.fingerprint,
        },
        endpoints: vec!["10.0.2.16:53318".parse().unwrap()],
    }
}

#[test]
fn development_route_verifies_identity_and_delivers_real_tls_request() {
    let peer = Peer::start();
    let original = advertised(&peer);
    let config = format!("{}={}", peer.device.id, peer.device.address);
    let candidate = development::prepare_with(original.clone(), &config);
    assert_eq!(candidate.endpoints[0].to_string(), peer.device.address);
    assert_eq!(candidate.endpoints[1], original.endpoints[0]);
    assert_eq!(candidate.advertisement, original.advertisement);
    let verified = probe::candidate(&candidate).expect("real TLS identity through dev route");
    let mut registry = PeerRegistry::default();
    let now = Instant::now();
    assert!(registry.observe(candidate.clone(), now));
    registry.verified(&candidate.fullname, verified, now);
    let snapshot = registry.snapshot(DiscoveryStatus::Ready, empty_snapshot("Sender").local);
    assert!(snapshot.device_is_available(peer.device.id));
    assert!(!snapshot.preview);
    assert_eq!(snapshot.devices.len(), 1);
    assert_eq!(snapshot.devices[0].address, peer.device.address);
    let mut item = SelectedItem::pending_path("route-check.txt".into(), false);
    item.size_bytes = Some(7);
    item.metadata_state = MetadataState::Ready;
    let draft = SendDraft {
        selected_device: Some(peer.device.id),
        items: vec![item],
        ..Default::default()
    };
    let request = TransferRequest::from_draft(
        &draft,
        super::tls::local_identity_id().unwrap(),
        "Windows route check".into(),
        "Windows".into(),
        now_ms(),
    )
    .unwrap();
    let ack = client::send(&snapshot.devices[0], &request).expect("production POST client");
    assert_eq!(ack.status, AckStatus::Received);
    assert_eq!(
        peer.events
            .recv_timeout(Duration::from_secs(1))
            .unwrap()
            .request,
        request
    );
}

#[test]
fn wifi_direct_candidate_retains_connectivity_method_after_tls_verification() {
    use crate::domain::ConnectivityMethod;

    let peer = Peer::start();
    let original = advertised(&peer);
    let config = format!("{}={}", peer.device.id, peer.device.address);
    let mut candidate = development::prepare_with(original, &config);
    candidate.fullname = format!("wifi-direct:{}", peer.device.id);

    let verified = probe::candidate(&candidate).expect("pinned TLS verification");
    assert!(verified.connection_candidates.iter().any(|route| {
        route.method == ConnectivityMethod::WifiDirect && route.address == peer.device.address
    }));
}

#[test]
fn development_route_cannot_bypass_uuid_or_certificate_checks() {
    let peer = Peer::start();
    let original = advertised(&peer);
    let unrelated = format!("{}={}", Uuid::new_v4(), peer.device.address);
    assert_eq!(
        development::prepare_with(original.clone(), &unrelated).endpoints,
        original.endpoints
    );
    let config = format!("{}={}", peer.device.id, peer.device.address);
    let candidate = development::prepare_with(original, &config);

    let mut wrong_id = candidate.clone();
    wrong_id.advertisement.id = Uuid::new_v4();
    assert_eq!(
        probe::candidate(&wrong_id),
        Err(ProbeError::IdentityMismatch)
    );
    let mut wrong_pin = candidate;
    wrong_pin.advertisement.fingerprint = [9; 32];
    assert!(probe::candidate(&wrong_pin).is_err());
    assert!(peer.events.is_empty());
}

#[test]
fn repeat_advertisement_preserves_verified_secondary_route() {
    let peer = Peer::start();
    let mut candidate = advertised(&peer);
    candidate.endpoints = vec![
        "127.0.0.1:0".parse().unwrap(),
        peer.device.address.parse().unwrap(),
    ];
    let verified = probe::candidate(&candidate).unwrap();
    let mut registry = PeerRegistry::default();
    let now = Instant::now();
    assert!(registry.observe(candidate.clone(), now));
    registry.verified(&candidate.fullname, verified, now);
    assert!(
        !registry.observe(candidate.clone(), now + Duration::from_secs(1)),
        "unchanged mDNS must not reset an already verified secondary route"
    );
    let snapshot = registry.snapshot(DiscoveryStatus::Ready, empty_snapshot("Sender").local);
    assert!(snapshot.device_is_available(peer.device.id));
    assert_eq!(snapshot.devices[0].address, peer.device.address);

    candidate.endpoints = vec!["127.0.0.1:1".parse().unwrap()];
    assert!(registry.observe(candidate, now + Duration::from_secs(2)));
    assert!(
        !registry
            .snapshot(DiscoveryStatus::Ready, empty_snapshot("Sender").local)
            .device_is_available(peer.device.id)
    );
}
