use super::super::{serve_connection, tls};
use crate::{
    domain::{
        Device, DeviceStatus, TrustState,
        request::{AckStatus, Decision, ErrorResponse, RequestError, TransferRequest},
        send::{MetadataState, SelectedItem, SendDraft},
    },
    services::{
        discovery::server::Channels,
        requests::{self, Inbox, client, http},
        transfer::sender,
    },
};
use std::{
    fs,
    io::Write,
    net::{TcpListener, TcpStream},
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

#[test]
fn real_tls_retry_recovers_after_a_transient_upload_rejection() {
    let identity = super::super::tests::identity();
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
        std::env::temp_dir().join(format!("dosend-retry-src-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&source_root).unwrap();
    let source_path = source_root.join("retry.bin");
    let contents = vec![0xA7; 64 * 1024];
    fs::write(&source_path, &contents).unwrap();
    let mut source = SelectedItem::pending_path(source_path, false);
    source.size_bytes = Some(contents.len() as u64);
    source.metadata_state = MetadataState::Ready;
    let draft = SendDraft {
        selected_device: Some(device.id),
        items: vec![source.clone()],
        ..Default::default()
    };
    let transfer = TransferRequest::from_draft(
        &draft,
        tls::local_identity_id().unwrap(),
        "Retry sender".into(),
        "Windows".into(),
        requests::now_ms(),
    )
    .unwrap();
    let receive_root =
        std::env::temp_dir().join(format!("dosend-retry-dst-{}", uuid::Uuid::new_v4()));
    let config = tls::server_config(&identity).unwrap();
    let info = Arc::new(Mutex::new(tls::device_info(&identity)));
    let (inbox, events) = Inbox::new();
    let channels = Channels {
        requests: inbox.clone(),
        introductions: None,
        receive_root: Some(PathBuf::from(&receive_root)),
        segments: crate::services::transfer::segments::SegmentRegistry::default(),
    };
    let server_config = config.clone();
    let server_info = info.clone();
    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        serve_connection(
            stream,
            server_config.clone(),
            server_info.clone(),
            channels.clone(),
        )
        .unwrap();
        let (stream, _) = listener.accept().unwrap();
        reject_first_upload_as_busy(stream, server_config.clone()).unwrap();
        let (stream, _) = listener.accept().unwrap();
        serve_connection(
            stream,
            server_config.clone(),
            server_info.clone(),
            channels.clone(),
        )
        .unwrap();
        let (stream, _) = listener.accept().unwrap();
        serve_connection(
            stream,
            server_config.clone(),
            server_info.clone(),
            channels.clone(),
        )
        .unwrap();
        let (stream, _) = listener.accept().unwrap();
        let _ = serve_connection(stream, server_config, server_info, channels);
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
    server.join().unwrap();

    assert_eq!(fs::read(receive_root.join("retry.bin")).unwrap(), contents);
    fs::remove_dir_all(receive_root).unwrap();
    fs::remove_dir_all(source_root).unwrap();
}

fn reject_first_upload_as_busy(
    stream: TcpStream,
    config: Arc<rustls::ServerConfig>,
) -> Result<(), String> {
    let connection = rustls::ServerConnection::new(config).map_err(|error| error.to_string())?;
    let mut stream = rustls::StreamOwned::new(connection, stream);
    stream
        .conn
        .complete_io(&mut stream.sock)
        .map_err(|error| error.to_string())?;
    let capabilities = crate::services::transfer::protocol::TransferCapabilities {
        protocol_version: crate::services::transfer::protocol::TRANSFER_VERSION,
        capabilities: vec![
            "connection-reuse-v1".to_owned(),
            "batch-transfer-v1".to_owned(),
        ],
        max_batch_files: crate::services::transfer::protocol::MAX_BATCH_FILES,
        max_batch_bytes: crate::services::transfer::protocol::MAX_BATCH_BYTES,
    };
    let head = http::read_head(&mut stream, 4096).map_err(|error| format!("{error:?}"))?;
    if head.start != "GET /v1/transfer/capabilities HTTP/1.1" {
        return Err("expected capabilities query".to_owned());
    }
    let _ = http::read_body(&mut stream, head, 4096).map_err(|error| format!("{error:?}"))?;
    let body = serde_json::to_vec(&capabilities).map_err(|error| error.to_string())?;
    let mut response = http::response("200 OK", &body);
    http::enable_keep_alive(&mut response);
    stream
        .write_all(&response)
        .map_err(|error| error.to_string())?;

    let head = http::read_head(&mut stream, 4096).map_err(|error| format!("{error:?}"))?;
    if head.start != "GET /v1/transport/capabilities HTTP/1.1" {
        return Err("expected transport capability query".to_owned());
    }
    let _ = http::read_body(&mut stream, head, 4096).map_err(|error| format!("{error:?}"))?;
    let mut response = http::response("404 Not Found", &[]);
    http::enable_keep_alive(&mut response);
    stream
        .write_all(&response)
        .map_err(|error| error.to_string())?;

    let head =
        http::read_head(&mut stream, 2 * 1024 * 1024).map_err(|error| format!("{error:?}"))?;
    if !head.start.starts_with("PUT /v1/transfer/") {
        return Err("expected file upload".to_owned());
    }
    let _ = http::read_body(&mut stream, head, 2 * 1024 * 1024)
        .map_err(|error| format!("{error:?}"))?;
    let body = serde_json::to_vec(&ErrorResponse {
        error: RequestError::Busy,
    })
    .map_err(|error| error.to_string())?;
    stream
        .write_all(&http::response("503 Service Unavailable", &body))
        .and_then(|_| stream.flush())
        .map_err(|error| error.to_string())
}
