use super::{
    DiscoveryStatus, empty_snapshot,
    introductions::{Introduction, IntroductionAck},
    mdns::Advertisement,
    registry::PeerRegistry,
    test_support::Peer,
};
use crate::{
    domain::{request::*, send::SendDraft},
    services::requests::{client, now_ms},
};
use std::time::{Duration, Instant};
use uuid::Uuid;

fn request(peer: &Peer) -> TransferRequest {
    let mut draft = SendDraft {
        selected_device: Some(peer.device.id),
        ..Default::default()
    };
    draft.add_text("owned TLS fixture".into());
    TransferRequest::from_draft(
        &draft,
        super::tls::local_identity_id().unwrap(),
        "Windows test".into(),
        "Windows".into(),
        now_ms(),
    )
    .unwrap()
}

#[test]
fn real_tls_rejection_reason_reaches_sender_without_creating_incoming_request() {
    let peer = Peer::start();
    let mut future = request(&peer);
    future.expires_at_unix_ms = now_ms() + 300_000;
    let body = serde_json::to_vec(&future).unwrap();
    let result = client::post::<RequestAck>(&peer.device, "/v1/transfer-requests", &body);
    assert_eq!(result, Err(RequestError::ClockSkew));
    assert!(peer.events.is_empty());
    let accepted = request(&peer);
    assert_eq!(
        client::send(&peer.device, &accepted).unwrap().status,
        AckStatus::Received
    );
    assert_eq!(
        peer.events
            .recv_timeout(Duration::from_secs(1))
            .unwrap()
            .request,
        accepted
    );
}

#[test]
fn real_tls_decisions_are_token_scoped_terminal_and_idempotent() {
    let peer = Peer::start();
    let first = request(&peer);
    assert_eq!(
        client::send(&peer.device, &first).unwrap().status,
        AckStatus::Received
    );
    assert_eq!(
        client::decision(&peer.device, &first, false).unwrap(),
        Decision::Pending
    );
    let mut forged = first.clone();
    forged.response_token = Uuid::new_v4();
    assert_eq!(
        client::decision(&peer.device, &forged, false),
        Err(RequestError::PolicyRejected)
    );
    assert_eq!(
        client::decision(&peer.device, &forged, true),
        Err(RequestError::PolicyRejected)
    );
    peer.inbox
        .decide(first.request_id, Decision::Accepted)
        .unwrap();
    assert_eq!(
        client::decision(&peer.device, &first, false).unwrap(),
        Decision::Accepted
    );
    assert_eq!(
        client::decision(&peer.device, &first, true).unwrap(),
        Decision::Accepted
    );
    assert_eq!(
        peer.inbox.decide(first.request_id, Decision::Rejected),
        Err(RequestError::Cancelled)
    );
    assert_eq!(
        client::send(&peer.device, &first).unwrap().status,
        AckStatus::Duplicate
    );
    assert_eq!(peer.events.len(), 1);
    let mut wrong_certificate = peer.device.clone();
    wrong_certificate.fingerprint = [8; 32];
    assert_eq!(
        client::decision(&wrong_certificate, &first, false),
        Err(RequestError::CertificateMismatch)
    );

    let second = request(&peer);
    client::send(&peer.device, &second).unwrap();
    peer.inbox
        .decide(second.request_id, Decision::Rejected)
        .unwrap();
    assert_eq!(
        client::decision(&peer.device, &second, false).unwrap(),
        Decision::Rejected
    );
    let third = request(&peer);
    client::send(&peer.device, &third).unwrap();
    assert_eq!(
        client::decision(&peer.device, &third, true).unwrap(),
        Decision::Cancelled
    );
    assert_eq!(
        peer.inbox.decide(third.request_id, Decision::Accepted),
        Err(RequestError::Cancelled)
    );
}

#[test]
fn real_tls_expired_and_legacy_requests_cannot_be_accepted() {
    let peer = Peer::start();
    let mut legacy = request(&peer);
    legacy.protocol_version = 1;
    assert_eq!(
        client::send(&peer.device, &legacy),
        Err(RequestError::UnsupportedVersion)
    );
    assert!(peer.events.is_empty());
    let mut expiring = request(&peer);
    expiring.expires_at_unix_ms = now_ms() + 100;
    client::send(&peer.device, &expiring).unwrap();
    std::thread::sleep(Duration::from_millis(110));
    assert_eq!(
        client::decision(&peer.device, &expiring, false),
        Err(RequestError::Expired)
    );
    assert_eq!(
        peer.inbox.decide(expiring.request_id, Decision::Accepted),
        Err(RequestError::Expired)
    );
}

fn introduction(origin: &Peer) -> Introduction {
    Introduction {
        advertisement: Advertisement {
            id: origin.device.id,
            name: origin.device.name.clone(),
            platform: "Windows".into(),
            kind: origin.device.kind,
            protocol_major: 1,
            fingerprint: origin.device.fingerprint,
        },
        addresses: vec!["192.168.1.25".parse().unwrap()],
        port: 53318,
    }
}

#[test]
fn reciprocal_introduction_uses_real_tls_then_verifies_reverse_identity_without_mdns() {
    let origin = Peer::start();
    let recipient = Peer::start();
    let intro = introduction(&origin);
    let body = serde_json::to_vec(&intro).unwrap();
    let ack: IntroductionAck =
        client::post(&recipient.device, "/v1/discovery/introduce", &body).unwrap();
    assert_eq!(ack.device_id, recipient.device.id);
    let candidate = recipient
        .introductions
        .recv_timeout(Duration::from_secs(1))
        .unwrap();
    assert_eq!(candidate.advertisement.id, origin.device.id);
    assert!(candidate.fullname.starts_with("introduction:"));
    // The test tunnel is explicit, just like the desktop emulator route; no production fake peers.
    let candidate = super::development::prepare_with(
        candidate,
        &format!("{}={}", origin.device.id, origin.device.address),
    );
    let verified = super::probe::candidate(&candidate).unwrap();
    let mut registry = PeerRegistry::default();
    let now = Instant::now();
    assert!(registry.observe(candidate.clone(), now));
    registry.verified(&candidate.fullname, verified, now);
    let snapshot = registry.snapshot(DiscoveryStatus::Ready, empty_snapshot("Receiver").local);
    assert!(snapshot.device_is_available(origin.device.id));
    assert!(!snapshot.preview);
    assert_eq!(snapshot.devices.len(), 1);
}

#[test]
fn introductions_reject_self_public_loopback_oversized_and_invalid_identity() {
    let origin = Peer::start();
    let recipient = Peer::start();
    let base = introduction(&origin);
    let mut invalid = Vec::new();
    for address in ["127.0.0.1", "0.0.0.0", "8.8.8.8"] {
        let mut intro = base.clone();
        intro.addresses = vec![address.parse().unwrap()];
        invalid.push(intro);
    }
    let mut own = base.clone();
    own.advertisement.id = recipient.device.id;
    invalid.push(own);
    let mut nil = base.clone();
    nil.advertisement.id = Uuid::nil();
    invalid.push(nil);
    let mut zero = base.clone();
    zero.port = 0;
    invalid.push(zero);
    let mut many = base.clone();
    many.addresses = vec!["192.168.1.25".parse().unwrap(); 9];
    invalid.push(many);
    let mut name = base.clone();
    name.advertisement.name = "bad\nname".into();
    invalid.push(name);
    for intro in invalid {
        let result = client::post::<IntroductionAck>(
            &recipient.device,
            "/v1/discovery/introduce",
            &serde_json::to_vec(&intro).unwrap(),
        );
        assert!(result.is_err());
    }
    assert!(recipient.introductions.is_empty());
}
