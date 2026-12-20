use super::tls;
use crate::{
    domain::{
        Device, DeviceStatus, TrustState,
        request::{AckStatus, Decision},
        send::{MetadataState, SelectedItem, SendDraft},
    },
    services::{
        discovery::{
            quic::{self, QuicServer},
            server::Channels,
        },
        requests::{self, Inbox, client},
        transfer::sender,
    },
};
use std::{
    fs::{self, File},
    io::{Read, Write},
    net::TcpListener,
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

#[test]
fn loopback_route_uses_tcp_tls_and_verifies_file_contents() {
    let identity = super::super::tests::identity();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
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

    // Loopback aliases deliberately stay on TCP TLS even when the peer advertises QUIC.
    // The separate segment-transfer test covers the large-file multi-socket path.
    let file_size = 4 * 1024 * 1024;
    let block = vec![0x5a; 1024 * 1024];
    let mut expected_hash = blake3::Hasher::new();
    let source_root = temp_dir("quic-source");
    let receive_root = temp_dir("quic-receive");
    fs::create_dir_all(&source_root).unwrap();
    let source_path = source_root.join("quic-payload.bin");
    let mut source_file = File::create(&source_path).unwrap();
    for _ in 0..file_size / block.len() as u64 {
        source_file.write_all(&block).unwrap();
        expected_hash.update(&block);
    }
    drop(source_file);
    let expected_hash = expected_hash.finalize();
    let mut source = SelectedItem::pending_path(source_path, false);
    source.size_bytes = Some(file_size);
    source.metadata_state = MetadataState::Ready;
    let draft = SendDraft {
        selected_device: Some(device.id),
        items: vec![source.clone()],
        ..Default::default()
    };
    let transfer = crate::domain::request::TransferRequest::from_draft(
        &draft,
        tls::local_identity_id().unwrap(),
        "QUIC sender".into(),
        "Windows".into(),
        requests::now_ms(),
    )
    .unwrap();

    let (inbox, events) = Inbox::new();
    let channels = Channels {
        requests: inbox.clone(),
        introductions: None,
        receive_root: Some(PathBuf::from(&receive_root)),
        segments: crate::services::transfer::segments::SegmentRegistry::default(),
    };
    let info = Arc::new(Mutex::new(tls::device_info(&identity)));
    let quic = QuicServer::start(
        &identity,
        &[endpoint],
        endpoint.port(),
        info.clone(),
        channels.clone(),
    )
    .unwrap();
    {
        let mut info = info.lock().unwrap();
        info.tcp_port = Some(endpoint.port());
        info.quic_port = Some(quic.port());
    }

    let config = tls::server_config(&identity).unwrap();
    let tcp_server = thread::spawn(move || {
        let mut workers = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(10);
        for _ in 0..2 {
            let (socket, _) = loop {
                match listener.accept() {
                    Ok(connection) => break connection,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(
                            Instant::now() < deadline,
                            "timed out accepting TCP control request"
                        );
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(error) => panic!("TCP listener failed: {error}"),
                }
            };
            let config = config.clone();
            let info = info.clone();
            let channels = channels.clone();
            workers.push(thread::spawn(move || {
                let _ = super::super::serve_connection(socket, config, info, channels);
            }));
        }
        drop(listener);
        for worker in workers {
            worker.join().unwrap();
        }
        2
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
    sender::send_files(&device, &transfer, &[source], &inbox).unwrap();
    assert_eq!(tcp_server.join().unwrap(), 2);
    drop(quic);

    let received_path = receive_root.join("quic-payload.bin");
    assert_eq!(fs::metadata(&received_path).unwrap().len(), file_size);
    let mut received = File::open(received_path).unwrap();
    let mut received_hash = blake3::Hasher::new();
    let mut buffer = vec![0; block.len()];
    loop {
        let read = received.read(&mut buffer).unwrap();
        if read == 0 {
            break;
        }
        received_hash.update(&buffer[..read]);
    }
    assert_eq!(received_hash.finalize(), expected_hash);
    fs::remove_dir_all(receive_root).unwrap();
    fs::remove_dir_all(source_root).unwrap();
}

#[test]
fn quic_rejects_a_peer_certificate_fingerprint_mismatch() {
    let identity = tls::local_identity().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = listener.local_addr().unwrap();
    let (inbox, _) = Inbox::new();
    let info = Arc::new(Mutex::new(tls::device_info(&identity)));
    let server = QuicServer::start(
        &identity,
        &[endpoint],
        endpoint.port(),
        info,
        Channels::from(inbox),
    )
    .unwrap();
    let mut wrong_fingerprint = identity.fingerprint;
    wrong_fingerprint[0] ^= 0xff;

    let error = match quic::connect_stream(
        identity.id,
        endpoint,
        server.port(),
        wrong_fingerprint,
        tls::local_identity_id().unwrap(),
        crate::services::discovery::network_generation(),
    ) {
        Ok(_) => panic!("QUIC accepted an unexpected certificate fingerprint"),
        Err(error) => error,
    };
    assert_eq!(
        error.kind(),
        std::io::ErrorKind::PermissionDenied,
        "{error}"
    );
}

#[test]
fn internet_candidate_uses_direct_quic_for_request_and_verified_file_transfer() {
    let sender_identity = tls::local_identity().unwrap();
    let receiver_identity = super::super::tests::identity();
    let bind: std::net::SocketAddr = "127.0.0.1:0".parse().unwrap();
    let source_root = temp_dir("internet-quic-source");
    let receive_root = temp_dir("internet-quic-receive");
    fs::create_dir_all(&source_root).unwrap();
    let source_path = source_root.join("internet-p2p.bin");
    let payload = vec![0x73; 2 * 1024 * 1024];
    fs::write(&source_path, &payload).unwrap();
    let mut expected = blake3::Hasher::new();
    expected.update(&payload);

    let (inbox, events) = Inbox::new();
    let channels = Channels {
        requests: inbox.clone(),
        introductions: None,
        receive_root: Some(receive_root.clone()),
        segments: crate::services::transfer::segments::SegmentRegistry::default(),
    };
    let receiver_info = Arc::new(Mutex::new(tls::device_info(&receiver_identity)));
    let receiver_server = QuicServer::start(
        &receiver_identity,
        &[bind],
        53_318,
        receiver_info.clone(),
        channels,
    )
    .unwrap();
    let (sender_inbox, _) = Inbox::new();
    let sender_server = QuicServer::start(
        &sender_identity,
        &[bind],
        53_318,
        Arc::new(Mutex::new(tls::device_info(&sender_identity))),
        Channels {
            requests: sender_inbox,
            introductions: None,
            receive_root: None,
            segments: crate::services::transfer::segments::SegmentRegistry::default(),
        },
    )
    .unwrap();
    {
        let mut info = receiver_info.lock().unwrap();
        info.quic_port = Some(receiver_server.port());
        info.capabilities.push("quic-v1".to_owned());
    }
    let route = std::net::SocketAddr::new(bind.ip(), receiver_server.port()).to_string();
    let device = Device {
        id: receiver_identity.id,
        name: receiver_identity.name.clone(),
        platform: "internet".into(),
        address: route.clone(),
        kind: receiver_identity.kind,
        available: true,
        status: DeviceStatus::Online,
        trust: TrustState::Trusted,
        fingerprint: receiver_identity.fingerprint,
        connection_candidates: vec![crate::domain::ConnectionCandidate {
            address: route,
            method: crate::domain::ConnectivityMethod::Internet,
            verified_latency_ms: 1,
        }],
    };
    let mut source = SelectedItem::pending_path(source_path, false);
    source.size_bytes = Some(payload.len() as u64);
    source.metadata_state = MetadataState::Ready;
    let draft = SendDraft {
        selected_device: Some(device.id),
        items: vec![source.clone()],
        ..Default::default()
    };
    let transfer = crate::domain::request::TransferRequest::from_draft(
        &draft,
        sender_identity.id,
        sender_identity.name,
        sender_identity.platform.into(),
        requests::now_ms(),
    )
    .unwrap();

    let generation = crate::services::discovery::network_generation();
    let sender_ice = quic::prepare_ice(
        transfer.request_id,
        sender_identity.id,
        std::net::SocketAddr::new(bind.ip(), receiver_server.port()),
        generation,
    )
    .unwrap();
    let receiver_ice_id = uuid::Uuid::new_v4();
    quic::store_remote_ice_offer(receiver_ice_id, sender_ice.clone(), generation).unwrap();
    let receiver_ice =
        quic::answer_ice_for_request(receiver_ice_id, receiver_identity.id, generation).unwrap();
    quic::start_ice(transfer.request_id, receiver_ice.clone(), true, generation).unwrap();
    let nominated_sender =
        quic::wait_ice_route(transfer.request_id, Duration::from_secs(10)).unwrap();
    let nominated_receiver =
        quic::wait_ice_route(receiver_ice_id, Duration::from_secs(10)).unwrap();
    assert_eq!(nominated_sender.remote.port(), receiver_server.port());
    assert_eq!(nominated_receiver.remote.port(), sender_server.port());

    let sender_restart = quic::runtime()
        .unwrap()
        .block_on(quic::create_ice_restart_offer(transfer.request_id))
        .unwrap();
    assert_ne!(
        sender_restart.username_fragment,
        sender_ice.username_fragment
    );
    let receiver_restart = quic::apply_ice_restart(receiver_ice_id, sender_restart, true).unwrap();
    assert_ne!(
        receiver_restart.username_fragment,
        receiver_ice.username_fragment
    );
    quic::apply_ice_restart(transfer.request_id, receiver_restart, false).unwrap();
    let nominated_sender =
        quic::wait_ice_route(transfer.request_id, Duration::from_secs(10)).unwrap();
    let nominated_receiver =
        quic::wait_ice_route(receiver_ice_id, Duration::from_secs(10)).unwrap();
    let nominated_sender_socket = quic::ice_socket_for_identity(
        sender_identity.id,
        std::net::SocketAddr::new(bind.ip(), receiver_server.port()),
    )
    .unwrap();
    let nominated_receiver_socket = quic::ice_socket_for_identity(
        receiver_identity.id,
        std::net::SocketAddr::new(bind.ip(), sender_server.port()),
    )
    .unwrap();
    assert_eq!(nominated_sender.local, nominated_sender_socket.local_addr());
    assert_eq!(
        nominated_receiver.local,
        nominated_receiver_socket.local_addr()
    );
    assert_eq!(
        nominated_sender.remote,
        std::net::SocketAddr::new(bind.ip(), receiver_server.port())
    );
    assert_eq!(
        nominated_receiver.remote,
        std::net::SocketAddr::new(bind.ip(), sender_server.port())
    );

    let mut preview = transfer.clone();
    preview.response_token = uuid::Uuid::new_v4();
    preview.sender_name = "Registered device name".to_owned();
    preview.sender_platform = "Unknown".to_owned();
    for (index, item) in preview.items.iter_mut().enumerate() {
        item.name = format!("Item {}", index + 1);
        item.mime_type = None;
    }
    assert_eq!(
        inbox
            .receive_signaled(
                preview.clone(),
                receiver_identity.id,
                sender_identity.fingerprint,
            )
            .unwrap()
            .status,
        AckStatus::Received
    );
    assert_eq!(
        events.recv_timeout(Duration::from_secs(2)).unwrap().request,
        preview
    );
    inbox
        .decide(transfer.request_id, Decision::Accepted)
        .unwrap();
    sender::send_files(&device, &transfer, &[source], &inbox).unwrap();
    let replaced = events.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(replaced.preview_replaced);
    assert_eq!(replaced.request, transfer);

    let received = fs::read(receive_root.join("internet-p2p.bin")).unwrap();
    assert_eq!(blake3::hash(&received), expected.finalize());
    quic::clear_ice(transfer.request_id);
    quic::clear_ice(receiver_ice_id);
    drop(sender_server);
    drop(receiver_server);
    fs::remove_dir_all(receive_root).unwrap();
    fs::remove_dir_all(source_root).unwrap();
}

fn temp_dir(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!("dosend-{label}-{}", uuid::Uuid::new_v4()))
}
