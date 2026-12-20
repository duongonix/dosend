//! Real loopback sockets and rustls, never a mock HTTP transport.
use super::{serve_connection, tls};
use crate::{
    domain::{Device, DeviceStatus, TrustState, request::*, send::SendDraft},
    services::requests::{self, Inbox, client, http},
};
use std::{
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

mod quic;
mod retry;
mod transport;

fn request(recipient: uuid::Uuid) -> TransferRequest {
    let mut draft = SendDraft {
        selected_device: Some(recipient),
        ..Default::default()
    };
    draft.add_text("this content must never leave the sender".into());
    TransferRequest::from_draft(
        &draft,
        tls::local_identity_id().unwrap(),
        "Real sender".into(),
        "Windows".into(),
        requests::now_ms(),
    )
    .unwrap()
}

#[test]
fn real_tls_acceptance_streams_and_verifies_file_contents() {
    use crate::domain::{
        request::Decision,
        send::{MetadataState, SelectedItem},
    };
    use crate::services::discovery::server::Channels;
    use crate::services::transfer::sender;
    use std::{fs, path::PathBuf};

    let identity = super::tests::identity();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = listener.local_addr().unwrap();
    let device = Device {
        id: identity.id,
        name: identity.name.clone(),
        platform: "Windows".into(),
        address: endpoint.to_string(),
        kind: identity.kind,
        available: true,
        status: DeviceStatus::Online,
        trust: TrustState::Unpaired,
        connection_candidates: vec![crate::domain::ConnectionCandidate {
            address: endpoint.to_string(),
            method: crate::domain::ConnectivityMethod::LocalNetwork,
            verified_latency_ms: 1,
        }],
        fingerprint: identity.fingerprint,
    };
    let source_root = std::env::temp_dir().join(format!("dosend-source-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&source_root).unwrap();
    let mut sources = Vec::new();
    let mut expected_files = Vec::new();
    for index in 0..6 {
        let name = format!("payload-{index}.bin");
        let path = source_root.join(&name);
        let contents = (0..128 * 1024)
            .map(|value| ((value + index) % 251) as u8)
            .collect::<Vec<_>>();
        fs::write(&path, &contents).unwrap();
        let mut source = SelectedItem::pending_path(path, false);
        source.size_bytes = Some(contents.len() as u64);
        source.metadata_state = MetadataState::Ready;
        sources.push(source);
        expected_files.push((name, contents));
    }
    let draft = SendDraft {
        selected_device: Some(device.id),
        items: sources.clone(),
        ..Default::default()
    };
    let transfer = TransferRequest::from_draft(
        &draft,
        tls::local_identity_id().unwrap(),
        "Real sender".into(),
        "Windows".into(),
        requests::now_ms(),
    )
    .unwrap();
    let receive_root = std::env::temp_dir().join(format!("dosend-e2e-{}", uuid::Uuid::new_v4()));
    let config = tls::server_config(&identity).unwrap();
    let info = Arc::new(Mutex::new(tls::device_info(&identity)));
    let (inbox, events) = Inbox::new();
    let channels = Channels {
        requests: inbox.clone(),
        introductions: None,
        receive_root: Some(PathBuf::from(&receive_root)),
        segments: crate::services::transfer::segments::SegmentRegistry::default(),
    };
    let connection_count = 3; // Control, batched upload, then authoritative session status.
    let server = thread::spawn(move || {
        for _ in 0..connection_count {
            let (stream, _) = listener.accept().unwrap();
            let _ = serve_connection(stream, config.clone(), info.clone(), channels.clone());
        }
    });

    assert_eq!(
        client::send(&device, &transfer).unwrap().status,
        AckStatus::Received
    );
    assert_eq!(
        events.recv_timeout(Duration::from_secs(2)).unwrap().request,
        transfer
    );
    inbox
        .decide(transfer.request_id, Decision::Accepted)
        .unwrap();
    sender::send_files(&device, &transfer, &sources, &inbox).unwrap();
    let status_query = crate::services::transfer::protocol::SessionStatusQuery {
        protocol_version: crate::services::transfer::protocol::TRANSFER_VERSION,
        request_id: transfer.request_id,
        response_token: transfer.response_token,
    };
    let status = client::post::<crate::services::transfer::protocol::SessionStatusAck>(
        &device,
        "/v1/transfer/session/status",
        &serde_json::to_vec(&status_query).unwrap(),
    )
    .unwrap();
    assert_eq!(status.decision, Decision::Accepted);
    assert_eq!(status.completed_files.len(), expected_files.len());
    assert!(status.active_files.is_empty());
    server.join().unwrap();

    for (name, contents) in expected_files {
        assert_eq!(fs::read(receive_root.join(name)).unwrap(), contents);
    }
    fs::remove_dir_all(receive_root).unwrap();
    fs::remove_dir_all(source_root).unwrap();
}

#[test]
fn real_tls_sender_reuses_bounded_worker_connections_across_files() {
    use crate::domain::{
        request::Decision,
        send::{MetadataState, SelectedItem},
    };
    use crate::services::discovery::server::Channels;
    use crate::services::transfer::sender;
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicBool, Ordering},
        time::Instant,
    };

    let identity = super::tests::identity();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = listener.local_addr().unwrap();
    let device = Device {
        id: identity.id,
        name: identity.name.clone(),
        platform: "Windows".into(),
        address: endpoint.to_string(),
        kind: identity.kind,
        available: true,
        status: DeviceStatus::Online,
        trust: TrustState::Unpaired,
        connection_candidates: vec![crate::domain::ConnectionCandidate {
            address: endpoint.to_string(),
            method: crate::domain::ConnectivityMethod::LocalNetwork,
            verified_latency_ms: 1,
        }],
        fingerprint: identity.fingerprint,
    };
    let source_root =
        std::env::temp_dir().join(format!("dosend-pool-source-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&source_root).unwrap();
    let mut sources = Vec::new();
    let mut expected = Vec::new();
    for index in 0..20 {
        let name = format!("large-small-{index}.bin");
        let contents = vec![index as u8; 300 * 1024];
        let path = source_root.join(&name);
        fs::write(&path, &contents).unwrap();
        let mut source = SelectedItem::pending_path(path, false);
        source.size_bytes = Some(contents.len() as u64);
        source.metadata_state = MetadataState::Ready;
        sources.push(source);
        expected.push((name, contents));
    }
    let draft = SendDraft {
        selected_device: Some(device.id),
        items: sources.clone(),
        ..Default::default()
    };
    let transfer = TransferRequest::from_draft(
        &draft,
        tls::local_identity_id().unwrap(),
        "Pool sender".into(),
        "Windows".into(),
        requests::now_ms(),
    )
    .unwrap();
    let receive_root =
        std::env::temp_dir().join(format!("dosend-pool-recv-{}", uuid::Uuid::new_v4()));
    let config = tls::server_config(&identity).unwrap();
    let info = Arc::new(Mutex::new(tls::device_info(&identity)));
    let (inbox, events) = Inbox::new();
    let channels = Channels {
        requests: inbox.clone(),
        introductions: None,
        receive_root: Some(PathBuf::from(&receive_root)),
        segments: crate::services::transfer::segments::SegmentRegistry::default(),
    };
    listener.set_nonblocking(true).unwrap();
    let sender_finished = Arc::new(AtomicBool::new(false));
    let server_finished = sender_finished.clone();
    let server = thread::spawn(move || {
        // Accept actual adaptive workers; other parallel tests may change the shared target.
        let mut connections = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    let config = config.clone();
                    let info = info.clone();
                    let channels = channels.clone();
                    connections.push(thread::spawn(move || {
                        let _ = serve_connection(stream, config, info, channels);
                    }));
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    if server_finished.load(Ordering::Acquire) {
                        break;
                    }
                    assert!(
                        Instant::now() < deadline,
                        "timed out accepting transfer sockets"
                    );
                    thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("listener failed: {error}"),
            }
        }
        let accepted = connections.len();
        for worker in connections {
            worker.join().unwrap();
        }
        accepted
    });

    assert_eq!(
        client::send(&device, &transfer).unwrap().status,
        AckStatus::Received
    );
    assert_eq!(
        events.recv_timeout(Duration::from_secs(2)).unwrap().request,
        transfer
    );
    inbox
        .decide(transfer.request_id, Decision::Accepted)
        .unwrap();
    let benchmark = std::env::var_os("DOSEND_LOOPBACK_BENCHMARK").is_some();
    let started = Instant::now();
    let transfer_result = sender::send_files(&device, &transfer, &sources, &inbox);
    let elapsed = started.elapsed();
    sender_finished.store(true, Ordering::Release);
    let connection_count = server.join().unwrap();
    transfer_result.unwrap();
    assert!(connection_count <= crate::services::transfer::resources::max_workers() + 1);
    assert!(connection_count < sources.len() + 1);
    if benchmark {
        let bytes = expected
            .iter()
            .map(|(_, contents)| contents.len() as u64)
            .sum::<u64>();
        println!(
            "DOSEND_LOOPBACK_BENCH workload=pooled-files bytes={bytes} elapsed_ms={} mib_per_second={:.2} sockets={connection_count}",
            elapsed.as_millis(),
            bytes as f64 / 1_048_576.0 / elapsed.as_secs_f64()
        );
    }

    for (name, contents) in expected {
        assert_eq!(fs::read(receive_root.join(name)).unwrap(), contents);
    }
    fs::remove_dir_all(receive_root).unwrap();
    fs::remove_dir_all(source_root).unwrap();
}

#[test]
fn real_tls_delivery_ack_duplicate_and_certificate_mismatch() {
    let identity = super::tests::identity();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = listener.local_addr().unwrap();
    let device = Device {
        id: identity.id,
        name: identity.name.clone(),
        platform: "Windows".into(),
        address: endpoint.to_string(),
        kind: identity.kind,
        available: true,
        status: DeviceStatus::Online,
        trust: TrustState::Unpaired,
        connection_candidates: vec![crate::domain::ConnectionCandidate {
            address: endpoint.to_string(),
            method: crate::domain::ConnectivityMethod::LocalNetwork,
            verified_latency_ms: 1,
        }],
        fingerprint: identity.fingerprint,
    };
    let config = tls::server_config(&identity).unwrap();
    let info = Arc::new(Mutex::new(tls::device_info(&identity)));
    let (inbox, events) = Inbox::new();
    let server = thread::spawn(move || {
        for _ in 0..4 {
            let (stream, _) = listener.accept().unwrap();
            let _ = serve_connection(stream, config.clone(), info.clone(), inbox.clone());
        }
    });
    let r = request(device.id);
    assert_eq!(
        client::send(&device, &r).unwrap().status,
        AckStatus::Received
    );
    let received = events.recv_timeout(Duration::from_secs(2)).unwrap();
    assert_eq!(received.request, r);
    assert_eq!(
        client::send(&device, &r).unwrap().status,
        AckStatus::Duplicate
    );
    assert!(events.try_recv().is_err());
    let mut invalid = r.clone();
    invalid.protocol_version = crate::domain::request::VERSION + 1;
    // Deliberately write the invalid body over the real TLS stream to test receiver-side validation.
    let body = serde_json::to_vec(&invalid).unwrap();
    let mut stream = tls::request_stream(
        endpoint,
        device.fingerprint,
        Duration::from_secs(1),
        Duration::from_secs(3),
    )
    .unwrap();
    use std::io::Write;
    write!(stream, "POST /v1/transfer-requests HTTP/1.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n", body.len()).unwrap();
    stream.write_all(&body).unwrap();
    stream.flush().unwrap();
    let response = http::read(&mut stream, 4096).unwrap();
    assert!(response.start.contains("426"));
    assert_eq!(
        serde_json::from_slice::<ErrorResponse>(&response.body)
            .unwrap()
            .error,
        RequestError::UnsupportedVersion
    );
    let mut changed = device.clone();
    changed.fingerprint = [7; 32];
    assert_eq!(
        client::send(&changed, &r),
        Err(RequestError::CertificateMismatch)
    );
    server.join().unwrap();
}
#[test]
fn real_tls_invalid_ack_is_rejected_and_deadline_covers_handshake() {
    let identity = super::tests::identity();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = listener.local_addr().unwrap();
    let config = tls::server_config(&identity).unwrap();
    let server = thread::spawn(move || {
        let (socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut stream =
            rustls::StreamOwned::new(rustls::ServerConnection::new(config).unwrap(), socket);
        http::read(&mut stream, MAX_BODY).unwrap();
        use std::io::Write;
        stream.write_all(&http::response("200 OK", b"{\"protocol_version\":1,\"request_id\":\"00000000-0000-0000-0000-000000000000\",\"status\":\"received\"}")).unwrap();
        stream.flush().unwrap();
    });
    let device = Device {
        id: identity.id,
        name: identity.name.clone(),
        platform: "Windows".into(),
        address: endpoint.to_string(),
        kind: identity.kind,
        available: true,
        status: DeviceStatus::Online,
        trust: TrustState::Unpaired,
        connection_candidates: vec![crate::domain::ConnectionCandidate {
            address: "127.0.0.1:53318".to_owned(),
            method: crate::domain::ConnectivityMethod::LocalNetwork,
            verified_latency_ms: 1,
        }],
        fingerprint: identity.fingerprint,
    };
    assert_eq!(
        client::send(&device, &request(device.id)),
        Err(RequestError::InvalidResponse)
    );
    server.join().unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let (_stream, _) = listener.accept().unwrap();
        thread::sleep(Duration::from_millis(180));
    });
    let mut stream = tls::request_stream(
        endpoint,
        identity.fingerprint,
        Duration::from_millis(100),
        Duration::from_millis(50),
    )
    .unwrap();
    use std::io::Write;
    let error = stream
        .write_all(b"GET / HTTP/1.1\r\n\r\n")
        .and_then(|_| stream.flush())
        .and_then(|_| {
            let mut b = [0];
            std::io::Read::read(&mut stream, &mut b).map(|_| ())
        })
        .unwrap_err();
    assert_eq!(client::io_error(error), RequestError::Timeout);
    server.join().unwrap();
}
#[test]
fn connection_refusal_has_a_bounded_error() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = listener.local_addr().unwrap();
    drop(listener);
    assert!(TcpStream::connect_timeout(&endpoint, Duration::from_secs(1)).is_err());
}
