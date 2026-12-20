//! Full TLS loopback coverage for the negotiated large-file segment protocol.
use std::{
    fs::{self, File, OpenOptions},
    io::Read,
    net::TcpListener,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use rcgen::{CertificateParams, DnType, KeyPair};
use uuid::Uuid;

use crate::{
    domain::{
        Device, DeviceStatus, TrustState,
        request::{AckStatus, Decision, TransferRequest},
        send::{MetadataState, SelectedItem, SendDraft},
    },
    services::{
        discovery::{
            identity::LocalIdentity,
            server::{self, tls},
        },
        requests::{self, Inbox},
        transfer::{
            protocol::{SessionStatusAck, SessionStatusQuery, TRANSFER_VERSION},
            sender,
        },
    },
};

#[test]
fn real_tls_parallel_segments_resume_after_a_dropped_connection() {
    const FILE_BYTES: u64 = crate::services::transfer::segments::MIN_SEGMENTED_FILE_BYTES;
    let benchmark = std::env::var_os("DOSEND_LOOPBACK_BENCHMARK").is_some();
    let identity = test_identity();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let primary = listener.local_addr().unwrap();
    let alternate_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    alternate_listener.set_nonblocking(true).unwrap();
    let alternate = alternate_listener.local_addr().unwrap();
    let device = Device {
        id: identity.id,
        name: identity.name.clone(),
        platform: "Windows".into(),
        address: primary.to_string(),
        kind: identity.kind,
        available: true,
        status: DeviceStatus::Online,
        trust: TrustState::Unpaired,
        connection_candidates: vec![
            crate::domain::ConnectionCandidate {
                address: primary.to_string(),
                method: crate::domain::ConnectivityMethod::LocalNetwork,
                verified_latency_ms: 1,
            },
            crate::domain::ConnectionCandidate {
                address: alternate.to_string(),
                method: crate::domain::ConnectivityMethod::LocalNetwork,
                verified_latency_ms: 2,
            },
        ],
        fingerprint: identity.fingerprint,
    };
    let source_root =
        std::env::temp_dir().join(format!("dosend-segment-source-{}", Uuid::new_v4()));
    let receive_root =
        std::env::temp_dir().join(format!("dosend-segment-receive-{}", Uuid::new_v4()));
    fs::create_dir_all(&source_root).unwrap();
    fs::create_dir_all(&receive_root).unwrap();
    let source_path = source_root.join("large-payload.bin");
    let source_file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&source_path)
        .unwrap();
    source_file.set_len(FILE_BYTES).unwrap();
    drop(source_file);
    let mut source = SelectedItem::pending_path(source_path.clone(), false);
    source.size_bytes = Some(FILE_BYTES);
    source.metadata_state = MetadataState::Ready;
    let transfer = TransferRequest::from_draft(
        &SendDraft {
            selected_device: Some(device.id),
            items: vec![source.clone()],
            ..Default::default()
        },
        tls::local_identity_id().unwrap(),
        "Windows sender".into(),
        "Windows".into(),
        requests::now_ms(),
    )
    .unwrap();

    let (inbox, events) = Inbox::new();
    let channels = server::Channels {
        requests: inbox.clone(),
        introductions: None,
        receive_root: Some(receive_root.clone()),
        segments: crate::services::transfer::segments::SegmentRegistry::default(),
    };
    let config = tls::server_config(&identity).unwrap();
    let info = Arc::new(Mutex::new(tls::device_info(&identity)));
    let alternate_config = tls::server_config(&identity).unwrap();
    let alternate_info = info.clone();
    let alternate_channels = channels.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let accepted_connections = Arc::new(AtomicUsize::new(0));
    let server_accepted = accepted_connections.clone();
    let server_stop = stop.clone();
    let server = thread::spawn(move || {
        let mut connections = Vec::new();
        while !server_stop.load(Ordering::Acquire) {
            match listener.accept() {
                Ok((stream, _)) => {
                    // Control and capability requests are the first two sockets.
                    // Dropping the next socket forces partial-segment recovery.
                    if server_accepted.fetch_add(1, Ordering::AcqRel) == 2 && !benchmark {
                        drop(stream);
                        continue;
                    }
                    let config = config.clone();
                    let info = info.clone();
                    let channels = channels.clone();
                    connections.push(thread::spawn(move || {
                        let _ = server::serve_connection(stream, config, info, channels);
                    }));
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(2));
                }
                Err(_) => break,
            }
        }
        for connection in connections {
            let _ = connection.join();
        }
    });
    let alternate_accepts = Arc::new(AtomicUsize::new(0));
    let alternate_count = alternate_accepts.clone();
    let alternate_stop = stop.clone();
    let alternate_server = thread::spawn(move || {
        let mut connections = Vec::new();
        while !alternate_stop.load(Ordering::Acquire) {
            match alternate_listener.accept() {
                Ok((stream, _)) => {
                    alternate_count.fetch_add(1, Ordering::AcqRel);
                    let config = alternate_config.clone();
                    let info = alternate_info.clone();
                    let channels = alternate_channels.clone();
                    connections.push(thread::spawn(move || {
                        let _ = server::serve_connection(stream, config, info, channels);
                    }));
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(2));
                }
                Err(_) => break,
            }
        }
        for connection in connections {
            let _ = connection.join();
        }
    });

    assert_eq!(
        requests::client::send(&device, &transfer).unwrap().status,
        AckStatus::Received
    );
    assert_eq!(
        events.recv_timeout(Duration::from_secs(2)).unwrap().request,
        transfer
    );
    inbox
        .decide(transfer.request_id, Decision::Accepted)
        .unwrap();
    let started = Instant::now();
    sender::send_files(&device, &transfer, &[source], &inbox).unwrap();
    if !benchmark {
        assert!(alternate_accepts.load(Ordering::Acquire) > 0);
    }
    let elapsed = started.elapsed();
    if benchmark {
        println!(
            "DOSEND_LOOPBACK_BENCH workload=segmented-file bytes={FILE_BYTES} elapsed_ms={} mib_per_second={:.2} sockets={}",
            elapsed.as_millis(),
            FILE_BYTES as f64 / 1_048_576.0 / elapsed.as_secs_f64(),
            accepted_connections.load(Ordering::Acquire)
        );
    }

    let query = SessionStatusQuery {
        protocol_version: TRANSFER_VERSION,
        request_id: transfer.request_id,
        response_token: transfer.response_token,
    };
    let status: SessionStatusAck = requests::client::post(
        &device,
        "/v1/transfer/session/status",
        &serde_json::to_vec(&query).unwrap(),
    )
    .unwrap();
    assert_eq!(status.completed_files.len(), 1);
    assert_eq!(status.completed_files[0].received_bytes, FILE_BYTES);

    stop.store(true, Ordering::Release);
    server.join().unwrap();
    alternate_server.join().unwrap();
    let published = receive_root.join("large-payload.bin");
    assert_eq!(fs::metadata(&published).unwrap().len(), FILE_BYTES);
    assert_eq!(hash_path(&source_path), hash_path(&published));
    fs::remove_dir_all(source_root).unwrap();
    fs::remove_dir_all(receive_root).unwrap();
}

fn test_identity() -> LocalIdentity {
    let key = KeyPair::generate().unwrap();
    let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
    params
        .distinguished_name
        .push(DnType::CommonName, "Segment transfer test");
    let certificate = params.self_signed(&key).unwrap();
    let certificate_der = certificate.der().as_ref().to_vec();
    LocalIdentity {
        id: Uuid::new_v4(),
        name: "Windows segment peer".into(),
        platform: "Windows",
        kind: crate::domain::DeviceKind::Desktop,
        fingerprint: tls::fingerprint(&certificate_der),
        certificate_der,
        private_key_der: key.serialize_der(),
    }
}

fn hash_path(path: &std::path::Path) -> [u8; 32] {
    let mut file = File::open(path).unwrap();
    let mut hasher = blake3::Hasher::new();
    let mut buffer = [0_u8; 256 * 1024];
    loop {
        let read = file.read(&mut buffer).unwrap();
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    *hasher.finalize().as_bytes()
}
