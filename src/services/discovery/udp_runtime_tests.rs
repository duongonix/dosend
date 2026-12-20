use super::*;

/// Uses the Windows LAN interface and real UDP sockets, without another device.
#[test]
#[ignore = "requires an active local IPv4 interface and exclusive discovery port"]
fn udp_lan_query_response_and_candidate_round_trip() {
    let address = interfaces::enumerate()
        .unwrap()
        .into_iter()
        .find_map(|interface| match interface.endpoint.ip() {
            IpAddr::V4(ip) => Some(ip),
            _ => None,
        })
        .expect("active local IPv4 interface required");
    let identity = LocalIdentity::load_or_create("UDP LAN fixture").unwrap();
    let mut discovery = UdpDiscovery::start(identity.clone()).unwrap();
    let peer = UdpSocket::bind((address, 0)).unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
    let endpoint = LocalEndpoint {
        port: 53_318,
        addresses: vec![SocketAddr::from((address, 53_318))],
    };
    let nonce = Uuid::new_v4();
    let peer_id = Uuid::new_v4();
    let query = Packet::Query {
        version: 1,
        nonce,
        sender_id: peer_id,
    };
    peer.send_to(
        &serde_json::to_vec(&query).unwrap(),
        (address, DISCOVERY_PORT),
    )
    .unwrap();
    discovery.poll(&[], Some(&endpoint), true, Instant::now());
    let mut buffer = [0; MAX_PACKET_BYTES];
    let (size, _) = peer.recv_from(&mut buffer).unwrap();
    match serde_json::from_slice::<Packet>(&buffer[..size]).unwrap() {
        Packet::Response {
            nonce: echoed,
            device_id,
            port,
            ..
        } => {
            assert_eq!(echoed, nonce);
            assert_eq!(device_id, identity.id);
            assert_eq!(port, endpoint.port);
        }
        _ => panic!("expected discovery response"),
    }
    let response_nonce = Uuid::new_v4();
    discovery.pending.insert(response_nonce, Instant::now());
    let response = Packet::Response {
        version: 1,
        nonce: response_nonce,
        device_id: peer_id,
        port: 53_318,
        fingerprint: [7; 32],
        platform: "Android".to_owned(),
        kind: DeviceKind::Phone,
    };
    peer.send_to(
        &serde_json::to_vec(&response).unwrap(),
        (address, DISCOVERY_PORT),
    )
    .unwrap();
    let candidates = discovery.poll(&[], Some(&endpoint), true, Instant::now());
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].advertisement.id, peer_id);
    assert_eq!(
        candidates[0].endpoints,
        vec![SocketAddr::from((address, 53_318))]
    );
}
