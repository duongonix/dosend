use std::{
    collections::HashSet,
    io,
    net::SocketAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use quinn::{Connection, Endpoint, VarInt};
use tokio::{runtime::Handle, sync::Semaphore};

use super::{QuicIo, tls};
use crate::services::discovery::{
    quic_socket::IceUdpSocket,
    server::{self, Channels},
};

const PREFERRED_UDP_PORT: u16 = 53_318;

pub(super) fn bind_server_endpoints(
    config: quinn::ServerConfig,
    tcp_addresses: &[SocketAddr],
) -> io::Result<(Vec<Endpoint>, Vec<Arc<IceUdpSocket>>, u16, Vec<String>)> {
    let addresses = tcp_addresses
        .iter()
        .copied()
        .map(|mut address| {
            address.set_port(0);
            address
        })
        .collect::<HashSet<_>>();
    if addresses.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::AddrNotAvailable,
            "no local QUIC address",
        ));
    }
    let mut last_error = None;
    let udp_runtime =
        quinn::default_runtime().ok_or_else(|| io::Error::other("Quinn runtime is unavailable"))?;
    for preferred in [PREFERRED_UDP_PORT, 0] {
        let mut port = preferred;
        let mut endpoints = Vec::with_capacity(addresses.len());
        let mut sockets = Vec::with_capacity(addresses.len());
        let mut candidates = Vec::new();
        for address in &addresses {
            let mut bind_address = *address;
            bind_address.set_port(port);
            match std::net::UdpSocket::bind(bind_address).and_then(|socket| {
                let actual = socket.local_addr()?.port();
                if let Some(candidate) =
                    super::super::stun::reflexive_candidate(&socket, endpoints.len() + 1)
                    && !candidates.contains(&candidate)
                {
                    candidates.push(candidate);
                }
                let shared_socket = IceUdpSocket::new(socket)?;
                let endpoint = Endpoint::new_with_abstract_socket(
                    quinn::EndpointConfig::default(),
                    Some(config.clone()),
                    shared_socket.clone(),
                    udp_runtime.clone(),
                )?;
                Ok::<_, io::Error>((endpoint, shared_socket, actual))
            }) {
                Ok((endpoint, socket, actual)) => {
                    if port == 0 {
                        port = actual;
                    }
                    endpoints.push(endpoint);
                    sockets.push(socket);
                }
                Err(error) => {
                    last_error = Some(error);
                    endpoints.clear();
                    sockets.clear();
                    break;
                }
            }
        }
        if endpoints.len() == addresses.len() {
            return Ok((endpoints, sockets, port, candidates));
        }
    }
    Err(last_error
        .unwrap_or_else(|| io::Error::new(io::ErrorKind::AddrNotAvailable, "QUIC bind failed")))
}

pub(super) async fn run_server(
    endpoints: Vec<Endpoint>,
    stop: Arc<AtomicBool>,
    tcp_port: u16,
    info: Arc<Mutex<tls::DeviceInfo>>,
    channels: Channels,
) {
    let connection_slots = Arc::new(Semaphore::new(max_active_connections()));
    let stream_slots = Arc::new(Semaphore::new(max_active_streams()));
    for endpoint in &endpoints {
        tokio::spawn(accept_loop(
            endpoint.clone(),
            stop.clone(),
            connection_slots.clone(),
            stream_slots.clone(),
            tcp_port,
            info.clone(),
            channels.clone(),
        ));
    }
    while !stop.load(Ordering::Acquire) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn accept_loop(
    endpoint: Endpoint,
    stop: Arc<AtomicBool>,
    connection_slots: Arc<Semaphore>,
    stream_slots: Arc<Semaphore>,
    tcp_port: u16,
    info: Arc<Mutex<tls::DeviceInfo>>,
    channels: Channels,
) {
    while !stop.load(Ordering::Acquire) {
        let Some(incoming) = endpoint.accept().await else {
            break;
        };
        let Ok(connection_slot) = connection_slots.clone().try_acquire_owned() else {
            drop(incoming);
            continue;
        };
        let stream_slots = stream_slots.clone();
        let info = info.clone();
        let channels = channels.clone();
        tokio::spawn(async move {
            let connection = match incoming.await {
                Ok(connection) if has_expected_alpn(&connection) => connection,
                Ok(connection) => {
                    connection.close(VarInt::from_u32(1), b"ALPN mismatch");
                    return;
                }
                Err(_) => return,
            };
            let peer_ip = connection.remote_address().ip();
            let fingerprint = peer_fingerprint(&connection);
            while let Ok((send, receive)) = connection.accept_bi().await {
                let Ok(stream_slot) = stream_slots.clone().acquire_owned().await else {
                    break;
                };
                let stream_connection = connection.clone();
                let stream_info = info.clone();
                let stream_channels = channels.clone();
                let handle = Handle::current();
                tokio::task::spawn_blocking(move || {
                    let stream = QuicIo::new(handle, stream_connection, send, receive);
                    let _ = server::serve_authenticated(
                        stream,
                        peer_ip,
                        tcp_port,
                        fingerprint,
                        stream_info,
                        stream_channels,
                    );
                    drop(stream_slot);
                });
            }
            drop(connection_slot);
        });
    }
}

pub(super) fn has_expected_alpn(connection: &Connection) -> bool {
    connection
        .handshake_data()
        .and_then(|data| data.downcast::<quinn::crypto::rustls::HandshakeData>().ok())
        .and_then(|data| data.protocol)
        .is_some_and(|protocol| protocol == tls::QUIC_ALPN)
}

fn peer_fingerprint(connection: &Connection) -> Option<[u8; 32]> {
    let identity = connection.peer_identity()?;
    let certificates = identity
        .downcast::<Vec<rustls::pki_types::CertificateDer<'static>>>()
        .ok()?;
    certificates
        .first()
        .map(|certificate| tls::fingerprint(certificate.as_ref()))
}

fn max_active_connections() -> usize {
    if cfg!(any(target_os = "android", target_os = "ios")) {
        8
    } else {
        20
    }
}

fn max_active_streams() -> usize {
    if cfg!(any(target_os = "android", target_os = "ios")) {
        8
    } else {
        16
    }
}
