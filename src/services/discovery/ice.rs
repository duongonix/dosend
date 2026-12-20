//! RFC 8445 ICE session driver on the same UDP socket used by Quinn.
use std::{
    collections::HashMap,
    io,
    net::SocketAddr,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

use bytes::BytesMut;
use rtc_ice::{Agent, Event, agent::agent_config::AgentConfig, crypto, state::ConnectionState};
use rtc_shared::{TransportContext, TransportMessage, TransportProtocol};
use sansio::Protocol;
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use uuid::Uuid;

use super::quic_socket::{IceDatagram, IceUdpSocket};
use candidates::{add_remote, describe_agent, local_candidates, parse_candidate};

mod candidates;

const MAX_CANDIDATES: usize = 8;
const MAX_REMOTE_OFFERS: usize = 128;
const REMOTE_OFFER_TTL: Duration = Duration::from_secs(90);
const SESSION_TTL: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IceDescription {
    pub(crate) username_fragment: String,
    pub(crate) password: String,
    pub(crate) candidates: Vec<String>,
}

impl IceDescription {
    pub(crate) fn validate(&self) -> io::Result<()> {
        candidates::validate(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct IceRoute {
    pub(crate) local: SocketAddr,
    pub(crate) remote: SocketAddr,
}

#[derive(Clone, Copy, Debug)]
struct IceStatus {
    state: ConnectionState,
    route: Option<IceRoute>,
    controlling: bool,
}

struct Prepared {
    socket: Arc<IceUdpSocket>,
    agent: Agent,
    local: IceDescription,
    generation: u64,
}

struct Active {
    session: Arc<IceSession>,
    local: IceDescription,
}

enum Record {
    Prepared(Prepared),
    Active(Active),
}

struct IceSession {
    status: watch::Receiver<IceStatus>,
    commands: mpsc::Sender<Command>,
    stop: watch::Sender<bool>,
}

impl Drop for IceSession {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
    }
}

enum Command {
    CreateRestartOffer {
        reply: oneshot::Sender<io::Result<IceDescription>>,
    },
    ApplyRestart {
        remote: IceDescription,
        generate_local_credentials: bool,
        reply: oneshot::Sender<io::Result<IceDescription>>,
    },
}

static SESSIONS: OnceLock<Mutex<HashMap<Uuid, Record>>> = OnceLock::new();
static REMOTE_OFFERS: OnceLock<Mutex<HashMap<Uuid, (IceDescription, u64, Instant)>>> =
    OnceLock::new();

pub(crate) fn store_remote_offer(
    request_id: Uuid,
    description: IceDescription,
    generation: u64,
) -> io::Result<()> {
    description.validate()?;
    let mut offers = REMOTE_OFFERS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .map_err(|_| io::Error::other("ICE offer registry unavailable"))?;
    let now = Instant::now();
    offers.retain(|_, (_, _, expires_at)| *expires_at > now);
    if !offers.contains_key(&request_id) && offers.len() >= MAX_REMOTE_OFFERS {
        if let Some(oldest) = offers
            .iter()
            .min_by_key(|entry| (entry.1).2)
            .map(|(id, _)| *id)
        {
            offers.remove(&oldest);
        }
    }
    offers.insert(
        request_id,
        (description, generation, now + REMOTE_OFFER_TTL),
    );
    Ok(())
}

pub(crate) fn remote_offer(request_id: Uuid, generation: u64) -> io::Result<IceDescription> {
    let mut offers = REMOTE_OFFERS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .map_err(|_| io::Error::other("ICE offer registry unavailable"))?;
    let now = Instant::now();
    let description = offers
        .get(&request_id)
        .and_then(|(description, current, expires_at)| {
            (*current == generation && *expires_at > now).then(|| description.clone())
        });
    match description {
        Some(description) => Ok(description),
        None => {
            offers.remove(&request_id);
            Err(io::Error::new(
                io::ErrorKind::NotFound,
                "remote ICE offer missing or expired",
            ))
        }
    }
}

pub(crate) fn prepare(
    request_id: Uuid,
    socket: Arc<IceUdpSocket>,
    mapped_candidates: &[String],
    generation: u64,
) -> io::Result<IceDescription> {
    let now = Instant::now();
    let crypto = crypto::default_provider().map_err(io::Error::other)?;
    let config = AgentConfig {
        keepalive_interval: Some(Duration::from_secs(10)),
        disconnected_timeout: Some(Duration::from_secs(20)),
        failed_timeout: Some(Duration::from_secs(30)),
        ..Default::default()
    };
    let mut agent = Agent::new(now, Arc::new(config), crypto).map_err(io::Error::other)?;
    let local = local_candidates(socket.local_addr(), mapped_candidates);
    if local.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::AddrNotAvailable,
            "no local ICE candidate",
        ));
    }
    for raw in &local {
        let candidate = parse_candidate(raw)?;
        agent
            .add_local_candidate(candidate)
            .map_err(io::Error::other)?;
    }
    let description = describe_agent(&agent);
    description.validate()?;
    let mut sessions = registry()
        .lock()
        .map_err(|_| io::Error::other("ICE session registry unavailable"))?;
    sessions.remove(&request_id);
    sessions.insert(
        request_id,
        Record::Prepared(Prepared {
            socket,
            agent,
            local: description.clone(),
            generation,
        }),
    );
    Ok(description)
}

pub(crate) fn start(
    request_id: Uuid,
    remote: IceDescription,
    controlling: bool,
    generation: u64,
) -> io::Result<IceDescription> {
    remote.validate()?;
    let prepared = {
        let mut sessions = registry()
            .lock()
            .map_err(|_| io::Error::other("ICE session registry unavailable"))?;
        match sessions.remove(&request_id) {
            Some(Record::Prepared(prepared)) if prepared.generation == generation => prepared,
            Some(record @ Record::Active(_)) => {
                sessions.insert(request_id, record);
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "ICE session already started",
                ));
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "prepared ICE session missing",
                ));
            }
        }
    };
    let local = prepared.local.clone();
    let mut agent = prepared.agent;
    add_remote(&mut agent, &remote)?;
    agent
        .start_connectivity_checks(
            Instant::now(),
            controlling,
            remote.username_fragment,
            remote.password,
        )
        .map_err(io::Error::other)?;
    let session = spawn_agent(prepared.socket, agent, controlling, generation)?;
    registry()
        .lock()
        .map_err(|_| io::Error::other("ICE session registry unavailable"))?
        .insert(
            request_id,
            Record::Active(Active {
                session,
                local: local.clone(),
            }),
        );
    Ok(local)
}

pub(crate) fn wait_route(request_id: Uuid, timeout: Duration) -> io::Result<IceRoute> {
    let session = active_session(request_id)?;
    runtime_block_on(async move {
        tokio::time::timeout(timeout, async move {
            let mut status = session.status.clone();
            loop {
                let current = *status.borrow_and_update();
                if matches!(
                    current.state,
                    ConnectionState::Failed | ConnectionState::Closed
                ) {
                    return Err(io::Error::new(
                        io::ErrorKind::ConnectionRefused,
                        "ICE checks failed",
                    ));
                }
                if current.state == ConnectionState::Connected
                    && let Some(route) = current.route
                {
                    return Ok(route);
                }
                status.changed().await.map_err(|_| {
                    io::Error::new(io::ErrorKind::ConnectionAborted, "ICE session ended")
                })?;
            }
        })
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "ICE nomination timed out"))?
    })?
}

pub(crate) async fn create_restart_offer(request_id: Uuid) -> io::Result<IceDescription> {
    let session = active_session(request_id)?;
    let (reply, result) = oneshot::channel();
    session
        .commands
        .send(Command::CreateRestartOffer { reply })
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::ConnectionAborted, "ICE session ended"))?;
    let description = result.await.map_err(|_| {
        io::Error::new(
            io::ErrorKind::ConnectionAborted,
            "ICE restart offer was cancelled",
        )
    })??;
    if let Ok(mut sessions) = registry().lock()
        && let Some(Record::Active(active)) = sessions.get_mut(&request_id)
    {
        active.local = description.clone();
    }
    Ok(description)
}

pub(crate) fn apply_restart(
    request_id: Uuid,
    remote: IceDescription,
    generate_local_credentials: bool,
) -> io::Result<IceDescription> {
    remote.validate()?;
    let session = active_session(request_id)?;
    let description = runtime_block_on(async move {
        let (reply, result) = oneshot::channel();
        session
            .commands
            .send(Command::ApplyRestart {
                remote,
                generate_local_credentials,
                reply,
            })
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::ConnectionAborted, "ICE session ended"))?;
        result.await.map_err(|_| {
            io::Error::new(
                io::ErrorKind::ConnectionAborted,
                "ICE restart was cancelled",
            )
        })?
    })??;
    if let Ok(mut sessions) = registry().lock()
        && let Some(Record::Active(active)) = sessions.get_mut(&request_id)
    {
        active.local = description.clone();
    }
    Ok(description)
}

pub(crate) fn clear(request_id: Uuid) {
    if let Ok(mut sessions) = registry().lock() {
        sessions.remove(&request_id);
    }
    if let Some(offers) = REMOTE_OFFERS.get()
        && let Ok(mut offers) = offers.lock()
    {
        offers.remove(&request_id);
    }
}

pub(crate) fn clear_all() {
    if let Ok(mut sessions) = registry().lock() {
        sessions.clear();
    }
    if let Some(offers) = REMOTE_OFFERS.get()
        && let Ok(mut offers) = offers.lock()
    {
        offers.clear();
    }
}

pub(crate) fn first_candidate_address(description: &IceDescription) -> io::Result<SocketAddr> {
    description.validate()?;
    description
        .candidates
        .iter()
        .find_map(|candidate| {
            parse_candidate(candidate)
                .ok()
                .map(|candidate| candidate.addr())
        })
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::AddrNotAvailable,
                "remote ICE candidates unavailable",
            )
        })
}

fn spawn_agent(
    socket: Arc<IceUdpSocket>,
    agent: Agent,
    controlling: bool,
    generation: u64,
) -> io::Result<Arc<IceSession>> {
    let (status_tx, status) = watch::channel(IceStatus {
        state: agent.state(),
        route: None,
        controlling,
    });
    let (commands, command_rx) = mpsc::channel(4);
    let (stop, stop_rx) = watch::channel(false);
    let packets = socket.subscribe_ice();
    let session = Arc::new(IceSession {
        status,
        commands,
        stop,
    });
    crate::services::discovery::quic::runtime()?
        .handle()
        .spawn(run_agent(
            socket, agent, packets, command_rx, stop_rx, status_tx, generation,
        ));
    Ok(session)
}

async fn run_agent(
    socket: Arc<IceUdpSocket>,
    mut agent: Agent,
    mut packets: broadcast::Receiver<IceDatagram>,
    mut commands: mpsc::Receiver<Command>,
    mut stop: watch::Receiver<bool>,
    status: watch::Sender<IceStatus>,
    generation: u64,
) {
    let started = Instant::now();
    loop {
        if generation != super::network_generation() || started.elapsed() > SESSION_TTL {
            break;
        }
        while let Some(transmit) = agent.poll_write() {
            if let Err(error) = socket.send_ice(&transmit.message, transmit.transport.peer_addr) {
                if error.kind() != io::ErrorKind::WouldBlock {
                    log::debug!("ICE check datagram send failed: {}", error.kind());
                }
            }
        }
        while let Some(event) = agent.poll_event() {
            let mut current = *status.borrow();
            match event.event {
                Event::ConnectionStateChange(state) => current.state = state,
                Event::RoleChange(role) => current.controlling = role,
                Event::SelectedCandidatePairChange(local, remote) => {
                    current.route = Some(IceRoute {
                        local: local.base_addr(),
                        remote: remote.addr(),
                    });
                }
                _ => {}
            }
            let _ = status.send(current);
        }
        let deadline = agent
            .poll_timeout()
            .map(tokio::time::Instant::from_std)
            .unwrap_or_else(|| tokio::time::Instant::now() + Duration::from_millis(500));
        tokio::select! {
            _ = stop.changed() => break,
            command = commands.recv() => match command {
                Some(Command::CreateRestartOffer { reply }) => {
                    let result = agent
                        .generate_restart_credentials(String::new(), String::new())
                        .map(|()| describe_agent(&agent))
                        .map_err(io::Error::other);
                    let _ = reply.send(result);
                }
                Some(Command::ApplyRestart { remote, generate_local_credentials, reply }) => {
                    let result = restart_agent(
                        &mut agent,
                        &remote,
                        *status.borrow(),
                        generate_local_credentials,
                    );
                    match result {
                        Ok(description) => {
                            let mut current = *status.borrow();
                            current.state = agent.state();
                            current.route = None;
                            current.controlling = agent.role();
                            let _ = status.send(current);
                            let _ = reply.send(Ok(description));
                        }
                        Err(error) => { let _ = reply.send(Err(error)); }
                    }
                }
                None => break,
            },
            packet = packets.recv() => match packet {
                Ok(packet) => handle_packet(&mut agent, socket.local_addr(), packet),
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            },
            _ = tokio::time::sleep_until(deadline) => {
                if let Err(error) = agent.handle_timeout(Instant::now()) {
                    log::debug!("ICE timer step failed: {error}");
                }
            }
        }
    }
    let _ = agent.close();
    let mut current = *status.borrow();
    current.state = ConnectionState::Closed;
    current.route = None;
    let _ = status.send(current);
}

fn handle_packet(agent: &mut Agent, local: SocketAddr, packet: IceDatagram) {
    let input = TransportMessage::<BytesMut> {
        now: Instant::now(),
        transport: TransportContext {
            local_addr: local,
            peer_addr: packet.source,
            ecn: None,
            transport_protocol: TransportProtocol::UDP,
        },
        message: BytesMut::from(packet.bytes.as_slice()),
    };
    if let Err(error) = agent.handle_read(input) {
        log::trace!("ICE ignored an unauthenticated or unrelated STUN packet: {error}");
    }
}

fn restart_agent(
    agent: &mut Agent,
    remote: &IceDescription,
    previous: IceStatus,
    generate_local_credentials: bool,
) -> io::Result<IceDescription> {
    let now = Instant::now();
    if generate_local_credentials {
        agent
            .generate_restart_credentials(String::new(), String::new())
            .map_err(io::Error::other)?;
    }
    agent.apply_restart(now, true).map_err(io::Error::other)?;
    add_remote(agent, remote)?;
    let role = previous.controlling;
    agent
        .start_connectivity_checks(
            now,
            role,
            remote.username_fragment.clone(),
            remote.password.clone(),
        )
        .map_err(io::Error::other)?;
    Ok(describe_agent(agent))
}

fn active_session(request_id: Uuid) -> io::Result<Arc<IceSession>> {
    registry()
        .lock()
        .map_err(|_| io::Error::other("ICE session registry unavailable"))?
        .get(&request_id)
        .and_then(|record| match record {
            Record::Active(active) => Some(active.session.clone()),
            Record::Prepared(_) => None,
        })
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "active ICE session missing"))
}

fn registry() -> &'static Mutex<HashMap<Uuid, Record>> {
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn runtime_block_on<T>(future: impl std::future::Future<Output = T>) -> io::Result<T> {
    crate::services::discovery::quic::runtime().map(|runtime| runtime.block_on(future))
}
