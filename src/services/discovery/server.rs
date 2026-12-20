use std::{
    collections::HashMap,
    net::{Shutdown, SocketAddr, TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use super::{
    identity::LocalIdentity,
    interfaces::{self, InterfaceAddress},
    tls,
};
#[path = "server/connection.rs"]
mod connection;
#[path = "server/connection_helpers.rs"]
mod connection_helpers;
pub(crate) use connection::{RequestIo, serve_authenticated, serve_connection};

use crate::services::requests::Inbox;

#[derive(Clone)]
pub(crate) struct Channels {
    pub requests: Inbox,
    pub introductions: Option<flume::Sender<super::mdns::Candidate>>,
    pub receive_root: Option<PathBuf>,
    pub segments: crate::services::transfer::segments::SegmentRegistry,
}

impl From<Inbox> for Channels {
    fn from(requests: Inbox) -> Self {
        Self {
            requests,
            introductions: None,
            receive_root: None,
            segments: crate::services::transfer::segments::SegmentRegistry::default(),
        }
    }
}

const PREFERRED_PORT: u16 = 53_318;
const MAX_ACTIVE_CONNECTIONS: usize = if cfg!(any(target_os = "android", target_os = "ios")) {
    12
} else {
    20
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LocalEndpoint {
    pub port: u16,
    pub addresses: Vec<SocketAddr>,
}

pub(crate) struct LocalServer {
    endpoint: LocalEndpoint,
    visible: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
    info: Arc<Mutex<tls::DeviceInfo>>,
    listeners: Vec<ListenerTask>,
    context: AcceptContext,
    connections: Arc<ConnectionTasks>,
    quic: Option<super::quic::QuicServer>,
}

impl LocalServer {
    pub fn start(identity: &LocalIdentity, visible: bool, inbox: Channels) -> Result<Self, String> {
        let addresses = interfaces::enumerate().map_err(|error| format!("interfaces:{error}"))?;
        if addresses.is_empty() {
            return Err("no_local_addresses".to_owned());
        }
        let (listeners, endpoint) = bind_local_listeners(&addresses)?;
        let config = tls::server_config(identity)?;
        let visible = Arc::new(AtomicBool::new(visible));
        let stopped = Arc::new(AtomicBool::new(false));
        let mut device_info = tls::device_info(identity);
        device_info.tcp_port = Some(endpoint.port);
        let info = Arc::new(Mutex::new(device_info));
        let active = Arc::new(AtomicUsize::new(0));
        let connections = Arc::new(ConnectionTasks::default());
        let context = AcceptContext {
            config,
            visible: visible.clone(),
            stopped: stopped.clone(),
            info: info.clone(),
            active,
            connections: connections.clone(),
            inbox,
        };
        let mut listener_tasks = Vec::with_capacity(listeners.len());
        for listener in listeners {
            match start_listener(listener, context.clone()) {
                Ok(task) => listener_tasks.push(task),
                Err(error) => {
                    for task in &listener_tasks {
                        task.stop.store(true, Ordering::Release);
                    }
                    for task in listener_tasks {
                        let _ = task.thread.join();
                    }
                    return Err(error);
                }
            }
        }

        let quic = super::quic::QuicServer::start(
            identity,
            &endpoint.addresses,
            endpoint.port,
            info.clone(),
            context.inbox.clone(),
        )
        .ok();
        set_quic_capability(&info, quic.as_ref().map(super::quic::QuicServer::port));

        Ok(Self {
            endpoint,
            visible,
            stopped,
            info,
            listeners: listener_tasks,
            context,
            connections,
            quic,
        })
    }

    pub fn endpoint(&self) -> &LocalEndpoint {
        &self.endpoint
    }

    pub fn available(&self) -> bool {
        !self.endpoint.addresses.is_empty()
    }

    pub fn internet_candidates(&self) -> Vec<String> {
        self.quic
            .as_ref()
            .map(|quic| quic.internet_candidates().to_vec())
            .unwrap_or_default()
    }

    pub fn refresh_interfaces(&mut self, addresses: &[InterfaceAddress]) {
        let desired = addresses
            .iter()
            .map(|interface| {
                let mut endpoint = interface.endpoint;
                endpoint.set_port(self.endpoint.port);
                endpoint
            })
            .collect::<std::collections::HashSet<_>>();
        let mut retained = Vec::with_capacity(desired.len());
        for task in self.listeners.drain(..) {
            if desired.contains(&task.address) {
                retained.push(task);
            } else {
                task.stop.store(true, Ordering::Release);
                let _ = task.thread.join();
            }
        }
        self.listeners = retained;
        for address in desired {
            if self.listeners.iter().any(|task| task.address == address) {
                continue;
            }
            let Ok(listener) = TcpListener::bind(address) else {
                continue;
            };
            if let Ok(task) = start_listener(listener, self.context.clone()) {
                self.listeners.push(task);
            }
        }
        self.endpoint.addresses = self.listeners.iter().map(|task| task.address).collect();
        self.endpoint.addresses.sort_unstable();
        self.quic.take();
        let identity = tls::local_identity().ok();
        self.quic = identity.and_then(|identity| {
            super::quic::QuicServer::start(
                &identity,
                &self.endpoint.addresses,
                self.endpoint.port,
                self.info.clone(),
                self.context.inbox.clone(),
            )
            .ok()
        });
        set_quic_capability(
            &self.info,
            self.quic.as_ref().map(super::quic::QuicServer::port),
        );
    }

    pub fn set_visible(&self, visible: bool) {
        self.visible.store(visible, Ordering::Release);
    }

    pub fn set_name(&self, identity: &LocalIdentity) {
        if let Ok(mut info) = self.info.lock() {
            let tcp_port = info.tcp_port;
            let quic_port = info.quic_port;
            let mut updated = tls::device_info(identity);
            updated.tcp_port = tcp_port;
            updated.quic_port = quic_port;
            if quic_port.is_some() {
                updated.capabilities.push("quic-v1".to_owned());
            }
            *info = updated;
        }
    }
}

impl Drop for LocalServer {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        self.connections.shutdown_all();
        self.quic.take();
        for listener in &self.listeners {
            listener.stop.store(true, Ordering::Release);
        }
        for listener in self.listeners.drain(..) {
            let _ = listener.thread.join();
        }
        self.connections.shutdown_all();
        self.connections.join_workers();
    }
}

fn set_quic_capability(info: &Arc<Mutex<tls::DeviceInfo>>, port: Option<u16>) {
    if let Ok(mut info) = info.lock() {
        info.quic_port = port;
        info.capabilities
            .retain(|capability| capability != "quic-v1");
        if port.is_some_and(|port| port != 0) {
            info.capabilities.push("quic-v1".to_owned());
        }
    }
}

fn bind_local_listeners(
    addresses: &[InterfaceAddress],
) -> Result<(Vec<TcpListener>, LocalEndpoint), String> {
    for requested_port in [PREFERRED_PORT, 0] {
        let mut listeners = Vec::new();
        let mut actual_port = requested_port;
        let mut bound_addresses = Vec::new();
        for interface in addresses {
            let mut address = interface.endpoint;
            address.set_port(actual_port);
            if bound_addresses.contains(&address) {
                continue;
            }
            let listener = match TcpListener::bind(address) {
                Ok(listener) => listener,
                Err(_) => continue,
            };
            if actual_port == 0 {
                actual_port = listener
                    .local_addr()
                    .map_err(|error| format!("listener_address:{error}"))?
                    .port();
                address.set_port(actual_port);
            }
            listener
                .set_nonblocking(true)
                .map_err(|error| format!("listener_nonblocking:{error}"))?;
            bound_addresses.push(address);
            listeners.push(listener);
        }
        if !listeners.is_empty() {
            return Ok((
                listeners,
                LocalEndpoint {
                    port: actual_port,
                    addresses: bound_addresses,
                },
            ));
        }
    }
    Err("endpoint_bind_failed".to_owned())
}

struct ListenerTask {
    address: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

fn start_listener(listener: TcpListener, context: AcceptContext) -> Result<ListenerTask, String> {
    listener
        .set_nonblocking(true)
        .map_err(|error| format!("listener_nonblocking:{error}"))?;
    let address = listener
        .local_addr()
        .map_err(|error| format!("listener_address:{error}"))?;
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = stop.clone();
    let worker = thread::Builder::new()
        .name("dosend-identity-endpoint".to_owned())
        .spawn(move || accept_loop(listener, context, thread_stop))
        .map_err(|error| format!("listener_thread:{error}"))?;
    Ok(ListenerTask {
        address,
        stop,
        thread: worker,
    })
}

#[derive(Clone)]
struct AcceptContext {
    config: Arc<rustls::ServerConfig>,
    visible: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
    info: Arc<Mutex<tls::DeviceInfo>>,
    active: Arc<AtomicUsize>,
    connections: Arc<ConnectionTasks>,
    inbox: Channels,
}

fn accept_loop(listener: TcpListener, context: AcceptContext, listener_stop: Arc<AtomicBool>) {
    while !context.stopped.load(Ordering::Acquire) && !listener_stop.load(Ordering::Acquire) {
        context.connections.reap_finished();
        match listener.accept() {
            Ok((stream, _)) => {
                if !context.visible.load(Ordering::Acquire) || !reserve_connection(&context.active)
                {
                    continue;
                }
                let Some(connection_id) = context.connections.register(&stream) else {
                    context.active.fetch_sub(1, Ordering::AcqRel);
                    continue;
                };
                let config = context.config.clone();
                let visible = context.visible.clone();
                let active = ConnectionGuard {
                    active: context.active.clone(),
                    connections: context.connections.clone(),
                    id: connection_id,
                };
                let info = context.info.clone();
                let inbox = context.inbox.clone();
                if let Ok(worker) = thread::Builder::new()
                    .name("dosend-identity-request".to_owned())
                    .spawn(move || {
                        let _connection = active;
                        if visible.load(Ordering::Acquire) {
                            let _ = serve_connection(stream, config, info, inbox);
                        }
                    })
                {
                    context.connections.push_worker(worker);
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(75));
            }
            Err(_) => thread::sleep(Duration::from_millis(250)),
        }
    }
}

fn reserve_connection(active: &AtomicUsize) -> bool {
    active
        .fetch_update(Ordering::AcqRel, Ordering::Acquire, |count| {
            (count < MAX_ACTIVE_CONNECTIONS).then_some(count + 1)
        })
        .is_ok()
}

#[derive(Default)]
struct ConnectionTasks {
    next_id: AtomicU64,
    sockets: Mutex<HashMap<u64, TcpStream>>,
    workers: Mutex<Vec<JoinHandle<()>>>,
}

impl ConnectionTasks {
    fn register(&self, stream: &TcpStream) -> Option<u64> {
        let clone = stream.try_clone().ok()?;
        let id = self
            .next_id
            .fetch_add(1, Ordering::Relaxed)
            .saturating_add(1);
        self.sockets.lock().ok()?.insert(id, clone);
        Some(id)
    }

    fn remove(&self, id: u64) {
        if let Ok(mut sockets) = self.sockets.lock() {
            sockets.remove(&id);
        }
    }

    fn push_worker(&self, worker: JoinHandle<()>) {
        if let Ok(mut workers) = self.workers.lock() {
            workers.push(worker);
        }
    }

    fn reap_finished(&self) {
        let Ok(mut workers) = self.workers.lock() else {
            return;
        };
        let mut index = 0;
        while index < workers.len() {
            if workers[index].is_finished() {
                let worker = workers.swap_remove(index);
                let _ = worker.join();
            } else {
                index += 1;
            }
        }
    }

    fn shutdown_all(&self) {
        if let Ok(sockets) = self.sockets.lock() {
            for socket in sockets.values() {
                let _ = socket.shutdown(Shutdown::Both);
            }
        }
    }

    fn join_workers(&self) {
        let workers = self
            .workers
            .lock()
            .map(|mut workers| std::mem::take(&mut *workers));
        if let Ok(workers) = workers {
            for worker in workers {
                let _ = worker.join();
            }
        }
    }
}

struct ConnectionGuard {
    active: Arc<AtomicUsize>,
    connections: Arc<ConnectionTasks>,
    id: u64,
}

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        self.active.fetch_sub(1, Ordering::AcqRel);
        self.connections.remove(self.id);
    }
}

#[cfg(test)]
mod request_tests;
#[cfg(test)]
#[path = "server/segment_transfer_tests.rs"]
mod segment_transfer_tests;

#[cfg(test)]
mod tests {
    use std::{net::TcpListener, thread};

    use rcgen::{CertificateParams, DnType, KeyPair};
    use uuid::Uuid;

    use crate::domain::{DeviceKind, DeviceStatus, TrustState};

    use super::{serve_connection, tls};
    use crate::services::discovery::{identity::LocalIdentity, mdns::Advertisement};

    pub(super) fn identity() -> LocalIdentity {
        let key = KeyPair::generate().unwrap();
        let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
        params
            .distinguished_name
            .push(DnType::CommonName, "Dosend test identity");
        let certificate = params.self_signed(&key).unwrap();
        let certificate_der = certificate.der().as_ref().to_vec();
        let private_key_der = key.serialize_der();
        LocalIdentity {
            id: Uuid::new_v4(),
            name: "Test Windows device".to_owned(),
            platform: "Windows",
            kind: DeviceKind::Desktop,
            fingerprint: tls::fingerprint(&certificate_der),
            certificate_der,
            private_key_der,
        }
    }

    #[test]
    fn identity_endpoint_requires_the_advertised_certificate_fingerprint() {
        let identity = identity();
        let config = tls::server_config(&identity).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let info = std::sync::Arc::new(std::sync::Mutex::new(tls::device_info(&identity)));
        let server_info = info.clone();
        let server_config = config.clone();
        let server = thread::spawn(move || {
            for _ in 0..2 {
                let (stream, _) = listener.accept().unwrap();
                let _ = serve_connection(
                    stream,
                    server_config.clone(),
                    server_info.clone(),
                    crate::services::requests::Inbox::new().0,
                );
            }
        });
        let advertisement = Advertisement {
            id: identity.id,
            fingerprint: identity.fingerprint,
            name: identity.name.clone(),
            platform: identity.platform.to_owned(),
            kind: identity.kind,
            protocol_major: 1,
        };

        let verified =
            tls::probe(address, Some(identity.fingerprint), Some(&advertisement)).unwrap();
        assert_eq!(verified.id, identity.id);
        assert_eq!(verified.status, DeviceStatus::Online);
        assert_eq!(verified.trust, TrustState::Unpaired);

        let mismatch = tls::probe(address, Some([0; 32]), Some(&advertisement));
        assert_eq!(
            mismatch,
            Err(crate::services::discovery::tls::ProbeError::FingerprintMismatch)
        );
        server.join().unwrap();
    }
}
