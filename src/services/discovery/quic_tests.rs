use super::{
    QuicIo, QuicServer, TransportStream, connect_peer_from_endpoint, endpoint_for_sender,
    endpoint_registry, runtime, tls,
};
use crate::services::discovery::server::Channels;
use quinn::Endpoint;
use rcgen::{CertificateParams, DnType, KeyPair};
use std::{
    io::Write,
    net::SocketAddr,
    sync::{Arc, Mutex},
};
use uuid::Uuid;

#[test]
fn outbound_quic_reuses_the_registered_stun_endpoint_for_its_address_family() {
    let sender_id = Uuid::new_v4();
    let target: SocketAddr = "127.0.0.1:53318".parse().unwrap();
    let advertised_endpoint = runtime()
        .unwrap()
        .block_on(async { Endpoint::client("127.0.0.1:0".parse().unwrap()).unwrap() });
    let expected = advertised_endpoint.local_addr().unwrap();
    endpoint_registry()
        .lock()
        .unwrap()
        .insert(sender_id, vec![advertised_endpoint]);

    let _runtime = runtime().unwrap().enter();
    let selected = endpoint_for_sender(sender_id, target).unwrap();
    assert_eq!(selected.local_addr().unwrap(), expected);
    endpoint_registry().lock().unwrap().remove(&sender_id);
}

#[test]
fn shared_server_socket_performs_a_pinned_quic_http_exchange() {
    let sender = test_identity("QUIC sender socket fixture");
    let receiver = test_identity("QUIC receiver socket fixture");
    let address: SocketAddr = "127.0.0.1:0".parse().unwrap();
    let (sender_inbox, _) = crate::services::requests::Inbox::new();
    let (receiver_inbox, _) = crate::services::requests::Inbox::new();
    let sender_server = QuicServer::start(
        &sender,
        &[address],
        53_318,
        Arc::new(Mutex::new(tls::device_info(&sender))),
        Channels::from(sender_inbox),
    )
    .unwrap();
    let receiver_server = QuicServer::start(
        &receiver,
        &[address],
        53_318,
        Arc::new(Mutex::new(tls::device_info(&receiver))),
        Channels::from(receiver_inbox),
    )
    .unwrap();
    let target = SocketAddr::new(address.ip(), receiver_server.port());
    let endpoint = endpoint_for_sender(sender.id, target).unwrap();
    assert_eq!(endpoint.local_addr().unwrap().port(), sender_server.port());
    let runtime = runtime().unwrap();
    let (endpoint, connection) = runtime
        .block_on(connect_peer_from_endpoint(
            endpoint,
            target,
            receiver.fingerprint,
            &sender,
        ))
        .unwrap();
    let (send, receive) = runtime.block_on(connection.open_bi()).unwrap();
    let mut stream = TransportStream::Quic(QuicIo::new(
        runtime.handle().clone(),
        connection,
        send,
        receive,
    ));
    stream
        .write_all(b"GET /v1/transfer/capabilities HTTP/1.1\r\nHost: dosend.local\r\nConnection: close\r\n\r\n")
        .and_then(|_| stream.flush())
        .unwrap();
    let response = crate::services::requests::http::read(&mut stream, 4096).unwrap();
    assert!(response.start.starts_with("HTTP/1.1 200 "));
    assert!(
        response
            .body
            .windows(b"segmented-transfer-v1".len())
            .any(|part| part == b"segmented-transfer-v1")
    );
    let _ = endpoint.local_addr().unwrap();
    drop(sender_server);
    drop(receiver_server);
}

fn test_identity(name: &str) -> tls::LocalIdentity {
    let key = KeyPair::generate().unwrap();
    let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
    params.distinguished_name.push(DnType::CommonName, name);
    let certificate = params.self_signed(&key).unwrap();
    let certificate_der = certificate.der().as_ref().to_vec();
    tls::LocalIdentity {
        id: Uuid::new_v4(),
        name: name.to_owned(),
        platform: "Windows",
        kind: crate::domain::DeviceKind::Desktop,
        fingerprint: tls::fingerprint(&certificate_der),
        certificate_der,
        private_key_der: key.serialize_der(),
    }
}
