use super::super::tls;
use crate::services::{
    discovery::test_support::Peer,
    requests::http,
    transport::{TransportCapabilities, TransportKind},
};
use std::{io::Write, net::SocketAddr};

#[test]
fn transport_capabilities_are_returned_by_the_pinned_tls_peer() {
    let peer = Peer::start();
    let endpoint: SocketAddr = peer.device.address.parse().unwrap();
    let sender_id = tls::local_identity_id().unwrap();
    let mut stream = tls::transfer_stream(endpoint, peer.device.fingerprint, sender_id).unwrap();
    stream
        .write_all(
            b"GET /v1/transport/capabilities HTTP/1.1\r\nHost: dosend.local\r\nConnection: close\r\n\r\n",
        )
        .unwrap();
    stream.flush().unwrap();

    let response = http::read(&mut stream, 4096).unwrap();
    assert!(response.start.starts_with("HTTP/1.1 200 "));
    let capabilities: TransportCapabilities = serde_json::from_slice(&response.body).unwrap();
    assert_eq!(capabilities.device_id, peer.device.id);
    assert_eq!(capabilities.tcp_port, endpoint.port());
    assert_eq!(capabilities.quic_port, None);
    assert_eq!(capabilities.transports, vec![TransportKind::TcpTls]);
    capabilities
        .validate_for(peer.device.id, endpoint.port())
        .unwrap();
}
