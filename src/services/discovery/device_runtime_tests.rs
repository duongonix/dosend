//! Opt-in real-device smoke test. No server or UI is mocked.
use crate::{
    domain::{
        request::{AckStatus, TransferRequest},
        send::{MetadataState, SelectedItem, SendDraft},
    },
    services::requests::{client, now_ms},
};

#[test]
#[ignore = "requires an explicitly configured running Dosend peer"]
fn send_metadata_to_running_peer() {
    let endpoint = std::env::var("DOSEND_VERIFY_ENDPOINT")
        .expect("set DOSEND_VERIFY_ENDPOINT to the real peer/test tunnel")
        .parse()
        .expect("socket endpoint");
    let expected_id = std::env::var("DOSEND_VERIFY_RECIPIENT_ID")
        .expect("set the UUID advertised by the real peer")
        .parse::<uuid::Uuid>()
        .expect("recipient UUID");
    // Same first-seen behavior as manual connection. POST then pins the observed certificate.
    let device = super::tls::probe(endpoint, None, None).expect("real TLS identity response");
    assert_eq!(device.id, expected_id, "must reach the intended real peer");
    assert_eq!(device.platform, "Android");
    let mut draft = SendDraft {
        selected_device: Some(device.id),
        ..Default::default()
    };
    for name in ["Dosend-check-01.txt", "Dosend-check-02.txt"] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".tmp/transfer-request-fixtures")
            .join(name);
        let mut item = SelectedItem::pending_path(path.clone(), false);
        item.size_bytes = Some(
            std::fs::metadata(path)
                .expect("owned verification fixture")
                .len(),
        );
        item.mime_type = item.kind.mime_type(item.extension.as_deref());
        item.metadata_state = MetadataState::Ready;
        draft.items.push(item);
    }
    let request = TransferRequest::from_draft(
        &draft,
        super::tls::local_identity_id().unwrap(),
        "Windows verification".into(),
        "Windows".into(),
        now_ms(),
    )
    .expect("real fixture metadata");
    let ack = client::send(&device, &request).expect("real metadata request ACK");
    assert_eq!(ack.status, AckStatus::Received);
    let duplicate = client::send(&device, &request).expect("real duplicate ACK");
    assert_eq!(duplicate.status, AckStatus::Duplicate);
    println!(
        "peer={} platform={} request={} count={} bytes={:?} ack={:?} duplicate={:?}",
        device.id,
        device.platform,
        request.request_id,
        request.item_count,
        request.total_size,
        ack.status,
        duplicate.status
    );
}
