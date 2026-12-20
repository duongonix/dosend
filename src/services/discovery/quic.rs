//! Bounded QUIC endpoint and reusable peer connections for the existing HTTP data plane.
use std::{
    collections::{HashMap, HashSet},
    io::{self, Read, Write},
    net::{IpAddr, SocketAddr},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use quinn::{Connection, Endpoint, RecvStream, SendStream, VarInt};
use tokio::{
    io::AsyncWriteExt,
    runtime::{Handle, Runtime},
};
use uuid::Uuid;

use super::{
    server::{Channels, RequestIo},
    tls,
};
mod endpoint;
mod ice;
pub(crate) use ice::{
    answer_ice_for_request, apply_ice_restart, clear_all_ice, clear_ice, create_ice_restart_offer,
    prepare_ice, start_ice, store_remote_ice_offer, wait_ice_route,
};

const MAX_CLIENT_CONNECTIONS: usize = 32;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
const STREAM_OPEN_TIMEOUT: Duration = Duration::from_secs(8);

static RUNTIME: OnceLock<Runtime> = OnceLock::new();
static CLIENT_POOL: OnceLock<Mutex<HashMap<ClientKey, ClientEntry>>> = OnceLock::new();
static RESTARTED_ICE: OnceLock<Mutex<HashSet<Uuid>>> = OnceLock::new();
static SERVER_ENDPOINTS: OnceLock<Mutex<HashMap<Uuid, Vec<Endpoint>>>> = OnceLock::new();
static SERVER_SOCKETS: OnceLock<Mutex<HashMap<Uuid, Vec<Arc<super::quic_socket::IceUdpSocket>>>>> =
    OnceLock::new();
static SERVER_CANDIDATES: OnceLock<Mutex<HashMap<Uuid, Vec<String>>>> = OnceLock::new();

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
struct ClientKey {
    peer_id: Uuid,
    fingerprint: [u8; 32],
    address: SocketAddr,
    local_address: SocketAddr,
    sender_id: Uuid,
    network_generation: u64,
}

struct ClientEntry {
    endpoint: Endpoint,
    connection: Connection,
    last_used: Instant,
}

pub(crate) enum TransportStream {
    Tcp(Box<tls::TransferStream>),
    Quic(QuicIo),
}

impl Read for TransportStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Tcp(stream) => stream.read(buffer),
            Self::Quic(stream) => stream.read(buffer),
        }
    }
}

impl Write for TransportStream {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        match self {
            Self::Tcp(stream) => stream.write(buffer),
            Self::Quic(stream) => stream.write(buffer),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Tcp(stream) => stream.flush(),
            Self::Quic(stream) => stream.flush(),
        }
    }
}

pub(crate) struct QuicIo {
    handle: Handle,
    connection: Connection,
    send: SendStream,
    receive: RecvStream,
}

impl QuicIo {
    fn new(handle: Handle, connection: Connection, send: SendStream, receive: RecvStream) -> Self {
        Self {
            handle,
            connection,
            send,
            receive,
        }
    }
}

impl Read for QuicIo {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self
            .handle
            .block_on(self.receive.read(buffer))
            .map_err(|error| io::Error::other(error.to_string()))?
        {
            Some(read) => Ok(read),
            None => Ok(0),
        }
    }
}

impl Write for QuicIo {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.handle
            .block_on(self.send.write(buffer))
            .map_err(|error| io::Error::other(error.to_string()))
    }

    fn flush(&mut self) -> io::Result<()> {
        self.handle
            .block_on(self.send.flush())
            .map_err(|error| io::Error::other(error.to_string()))
    }
}

impl RequestIo for QuicIo {
    fn set_idle_timeout(&mut self, _timeout: Duration) {
        // Quinn owns the connection idle timeout and closes both directions when it expires.
        let _ = self.connection.remote_address();
    }
}

impl Drop for QuicIo {
    fn drop(&mut self) {
        // A dropped request/response stream is complete once its buffered bytes
        // are flushed. Resetting here can discard the final HTTP response frame.
        let _ = self.send.finish();
    }
}

pub(crate) struct QuicServer {
    identity_id: Uuid,
    endpoints: Vec<Endpoint>,
    sockets: Vec<Arc<super::quic_socket::IceUdpSocket>>,
    candidates: Vec<String>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    port: u16,
}

impl QuicServer {
    pub(crate) fn start(
        identity: &tls::LocalIdentity,
        tcp_addresses: &[SocketAddr],
        tcp_port: u16,
        info: Arc<Mutex<tls::DeviceInfo>>,
        channels: Channels,
    ) -> io::Result<Self> {
        let runtime = runtime()?;
        let config = tls::quic_server_config(identity).map_err(io::Error::other)?;
        let (endpoints, sockets, port, candidates) =
            runtime.block_on(async { endpoint::bind_server_endpoints(config, tcp_addresses) })?;
        let stop = Arc::new(AtomicBool::new(false));
        let server_stop = stop.clone();
        let server_endpoints = endpoints.clone();
        let handle = runtime.handle().clone();
        let thread = thread::Builder::new()
            .name("dosend-quic-listener".to_owned())
            .spawn(move || {
                handle.block_on(endpoint::run_server(
                    server_endpoints,
                    server_stop,
                    tcp_port,
                    info,
                    channels,
                ));
            })?;
        if let Ok(mut registered) = endpoint_registry().lock() {
            registered
                .entry(identity.id)
                .or_default()
                .extend(endpoints.iter().cloned());
        }
        if let Ok(mut registered) = socket_registry().lock() {
            registered
                .entry(identity.id)
                .or_default()
                .extend(sockets.iter().cloned());
        }
        if let Ok(mut registered) = candidate_registry().lock() {
            registered.insert(identity.id, candidates.clone());
        }
        Ok(Self {
            identity_id: identity.id,
            endpoints,
            sockets,
            candidates,
            stop,
            thread: Some(thread),
            port,
        })
    }

    pub(crate) fn port(&self) -> u16 {
        self.port
    }

    pub(crate) fn internet_candidates(&self) -> &[String] {
        &self.candidates
    }
}

impl Drop for QuicServer {
    fn drop(&mut self) {
        if let Ok(mut registered) = endpoint_registry().lock()
            && let Some(endpoints) = registered.get_mut(&self.identity_id)
        {
            let owned = self
                .endpoints
                .iter()
                .filter_map(|endpoint| endpoint.local_addr().ok())
                .collect::<HashSet<_>>();
            endpoints.retain(|endpoint| {
                endpoint
                    .local_addr()
                    .is_ok_and(|address| !owned.contains(&address))
            });
            if endpoints.is_empty() {
                registered.remove(&self.identity_id);
            }
        }
        if let Ok(mut registered) = socket_registry().lock()
            && let Some(sockets) = registered.get_mut(&self.identity_id)
        {
            let owned = self
                .sockets
                .iter()
                .map(|socket| socket.local_addr())
                .collect::<HashSet<_>>();
            sockets.retain(|socket| !owned.contains(&socket.local_addr()));
            if sockets.is_empty() {
                registered.remove(&self.identity_id);
            }
        }
        if let Ok(registered) = socket_registry().lock()
            && !registered.contains_key(&self.identity_id)
            && let Ok(mut candidates) = candidate_registry().lock()
        {
            candidates.remove(&self.identity_id);
        }
        self.stop.store(true, Ordering::Release);
        for endpoint in &self.endpoints {
            endpoint.close(VarInt::from_u32(0), b"server stopping");
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub(crate) fn connect_stream(
    peer_id: Uuid,
    address: SocketAddr,
    port: u16,
    fingerprint: [u8; 32],
    sender_id: Uuid,
    network_generation: u64,
) -> io::Result<TransportStream> {
    if port == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid QUIC port",
        ));
    }
    let target = SocketAddr::new(address.ip(), port);
    let endpoint = endpoint_for_sender(sender_id, target)?;
    connect_stream_on_endpoint(
        peer_id,
        target,
        fingerprint,
        sender_id,
        network_generation,
        endpoint,
    )
}

pub(crate) fn connect_stream_ice(
    peer_id: Uuid,
    request_id: Uuid,
    fingerprint: [u8; 32],
    sender_id: Uuid,
    network_generation: u64,
) -> io::Result<TransportStream> {
    let route = match wait_ice_route(request_id, Duration::from_secs(35)) {
        Ok(route) => route,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::TimedOut | io::ErrorKind::ConnectionRefused
            ) =>
        {
            invalidate_peer_connections(peer_id, sender_id);
            let should_restart = RESTARTED_ICE
                .get_or_init(|| Mutex::new(HashSet::new()))
                .lock()
                .is_ok_and(|mut requests| requests.insert(request_id));
            if !should_restart {
                return Err(error);
            }
            let runtime = runtime()?;
            if let Err(restart_error) =
                runtime.block_on(crate::services::cloudflare::begin_ice_restart(request_id))
            {
                return Err(io::Error::other(restart_error));
            }
            if network_generation != super::network_generation() {
                clear_ice(request_id);
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "network changed during ICE restart",
                ));
            }
            wait_ice_route(request_id, Duration::from_secs(35))?
        }
        Err(error) => return Err(error),
    };
    let endpoint = endpoint_for_local(sender_id, route.local)?;
    connect_stream_on_endpoint(
        peer_id,
        route.remote,
        fingerprint,
        sender_id,
        network_generation,
        endpoint,
    )
}

fn invalidate_peer_connections(peer_id: Uuid, sender_id: Uuid) {
    let Some(pool) = CLIENT_POOL.get() else {
        return;
    };
    if let Ok(mut entries) = pool.lock() {
        for (key, entry) in entries.iter_mut() {
            if key.peer_id == peer_id && key.sender_id == sender_id {
                entry
                    .connection
                    .close(VarInt::from_u32(0), b"ICE route restart");
            }
        }
        entries.retain(|key, _| key.peer_id != peer_id || key.sender_id != sender_id);
    }
}

fn connect_stream_on_endpoint(
    peer_id: Uuid,
    target: SocketAddr,
    fingerprint: [u8; 32],
    sender_id: Uuid,
    network_generation: u64,
    endpoint: Endpoint,
) -> io::Result<TransportStream> {
    let identity = tls::local_identity()?;
    if identity.id != sender_id {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "local sender identity mismatch",
        ));
    }
    let key = ClientKey {
        peer_id,
        fingerprint,
        address: target,
        local_address: endpoint.local_addr()?,
        sender_id,
        network_generation,
    };
    let runtime = runtime()?;
    let pool = CLIENT_POOL.get_or_init(|| Mutex::new(HashMap::new()));
    let mut entries = pool
        .lock()
        .map_err(|_| io::Error::other("QUIC connection pool unavailable"))?;
    entries.retain(|entry_key, entry| {
        entry_key.network_generation == network_generation
            && entry.connection.close_reason().is_none()
    });
    let (endpoint, connection) = if let Some(entry) = entries.get_mut(&key) {
        entry.last_used = Instant::now();
        (entry.endpoint.clone(), entry.connection.clone())
    } else {
        let (endpoint, connection) = runtime.block_on(connect_peer_from_endpoint(
            endpoint,
            target,
            fingerprint,
            &identity,
        ))?;
        if entries.len() >= MAX_CLIENT_CONNECTIONS
            && let Some(oldest) = entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(key, _)| key.clone())
        {
            entries.remove(&oldest);
        }
        entries.insert(
            key,
            ClientEntry {
                endpoint: endpoint.clone(),
                connection: connection.clone(),
                last_used: Instant::now(),
            },
        );
        (endpoint, connection)
    };
    drop(entries);
    let (send, receive) = runtime.block_on(async {
        tokio::time::timeout(STREAM_OPEN_TIMEOUT, connection.open_bi())
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "QUIC stream limit timeout"))?
            .map_err(|error| io::Error::other(error.to_string()))
    })?;
    let _ = endpoint.local_addr()?;
    Ok(TransportStream::Quic(QuicIo::new(
        runtime.handle().clone(),
        connection,
        send,
        receive,
    )))
}

async fn connect_peer_from_endpoint(
    endpoint: Endpoint,
    target: SocketAddr,
    fingerprint: [u8; 32],
    identity: &tls::LocalIdentity,
) -> io::Result<(Endpoint, Connection)> {
    let client_config = tls::quic_client_config(fingerprint, identity)?;
    let connecting = endpoint
        .connect_with(client_config, target, "dosend.local")
        .map_err(io::Error::other)?;
    let connection = tokio::time::timeout(CONNECT_TIMEOUT, connecting)
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "QUIC handshake timeout"))?
        .map_err(|error| {
            let kind = if error
                .to_string()
                .contains("certificate fingerprint mismatch")
            {
                io::ErrorKind::PermissionDenied
            } else {
                io::ErrorKind::ConnectionRefused
            };
            io::Error::new(kind, error.to_string())
        })?;
    if !endpoint::has_expected_alpn(&connection) {
        connection.close(VarInt::from_u32(1), b"ALPN mismatch");
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "QUIC ALPN mismatch",
        ));
    }
    Ok((endpoint, connection))
}

fn endpoint_registry() -> &'static Mutex<HashMap<Uuid, Vec<Endpoint>>> {
    SERVER_ENDPOINTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn socket_registry() -> &'static Mutex<HashMap<Uuid, Vec<Arc<super::quic_socket::IceUdpSocket>>>> {
    SERVER_SOCKETS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn candidate_registry() -> &'static Mutex<HashMap<Uuid, Vec<String>>> {
    SERVER_CANDIDATES.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn ice_socket_for_identity(
    identity_id: Uuid,
    target: SocketAddr,
) -> io::Result<Arc<super::quic_socket::IceUdpSocket>> {
    let route_ip = route_local_ip(target)?;
    socket_registry()
        .lock()
        .ok()
        .and_then(|registered| registered.get(&identity_id).cloned())
        .and_then(|sockets| {
            sockets
                .into_iter()
                .find(|socket| socket.local_addr().ip() == route_ip)
        })
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::AddrNotAvailable,
                "ICE UDP socket unavailable",
            )
        })
}

fn endpoint_for_sender(sender_id: Uuid, target: SocketAddr) -> io::Result<Endpoint> {
    let route_ip = route_local_ip(target)?;
    if let Some(endpoint) = endpoint_registry()
        .lock()
        .ok()
        .and_then(|registered| registered.get(&sender_id).cloned())
        .and_then(|endpoints| {
            endpoints.into_iter().find(|endpoint| {
                endpoint
                    .local_addr()
                    .is_ok_and(|local| local.ip() == route_ip)
            })
        })
    {
        return Ok(endpoint);
    }
    let bind_address = match target.ip() {
        IpAddr::V4(_) => SocketAddr::from(([0, 0, 0, 0], 0)),
        IpAddr::V6(_) => SocketAddr::from(([0, 0, 0, 0, 0, 0, 0, 0], 0)),
    };
    let _runtime = runtime()?.enter();
    Endpoint::client(bind_address)
}

// UDP connect selects the OS route without transmitting a datagram.
fn route_local_ip(target: SocketAddr) -> io::Result<IpAddr> {
    let bind = if target.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let socket = std::net::UdpSocket::bind(bind)?;
    socket.connect(target)?;
    Ok(socket.local_addr()?.ip())
}

fn endpoint_for_local(sender_id: Uuid, local: SocketAddr) -> io::Result<Endpoint> {
    endpoint_registry()
        .lock()
        .ok()
        .and_then(|registered| registered.get(&sender_id).cloned())
        .and_then(|endpoints| {
            endpoints
                .into_iter()
                .find(|endpoint| endpoint.local_addr().is_ok_and(|address| address == local))
        })
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::AddrNotAvailable,
                "nominated ICE socket is unavailable",
            )
        })
}

pub(super) fn runtime() -> io::Result<&'static Runtime> {
    if let Some(runtime) = RUNTIME.get() {
        return Ok(runtime);
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let _ = RUNTIME.set(runtime);
    RUNTIME
        .get()
        .ok_or_else(|| io::Error::other("QUIC runtime unavailable"))
}

#[cfg(test)]
#[path = "quic_tests.rs"]
mod tests;
