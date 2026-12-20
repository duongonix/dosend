//! Bounded IPv4 LAN discovery fallback; candidates still require TLS verification.
use std::{
    collections::HashMap,
    io,
    net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::DeviceKind;

use super::{
    identity::LocalIdentity,
    interfaces::{self, InterfaceAddress},
    mdns::{Advertisement, Candidate},
    server::LocalEndpoint,
};

const DISCOVERY_PORT: u16 = 53_319;
const PACKET_VERSION: u8 = 1;
const MAX_PACKET_BYTES: usize = 1_400;
const MAX_DATAGRAMS_PER_POLL: usize = 32;
const MAX_CANDIDATES_PER_POLL: usize = 16;
const MAX_TRACKED_SOURCES: usize = 128;
const MAX_TRACKED_NONCES: usize = 512;
const MAX_REQUESTS_PER_SECOND: u8 = 8;
const SOURCE_WINDOW: Duration = Duration::from_secs(1);
const SOURCE_RETENTION: Duration = Duration::from_secs(60);
const NONCE_RETENTION: Duration = Duration::from_secs(20);
const BROADCAST_INTERVAL: Duration = Duration::from_secs(6);
const MAX_JITTER: Duration = Duration::from_secs(3);

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Packet {
    Query {
        version: u8,
        nonce: Uuid,
        sender_id: Uuid,
    },
    Response {
        version: u8,
        nonce: Uuid,
        device_id: Uuid,
        port: u16,
        fingerprint: [u8; 32],
        platform: String,
        kind: DeviceKind,
    },
}

#[derive(Clone, Copy)]
struct SourceRate {
    window: Instant,
    last_seen: Instant,
    count: u8,
}

pub(crate) struct UdpDiscovery {
    socket: UdpSocket,
    identity: LocalIdentity,
    pending: HashMap<Uuid, Instant>,
    seen_queries: HashMap<(IpAddr, Uuid), Instant>,
    seen_responses: HashMap<(Uuid, Uuid), Instant>,
    source_rates: HashMap<IpAddr, SourceRate>,
    next_broadcast: Instant,
}

impl UdpDiscovery {
    pub fn start(identity: LocalIdentity) -> io::Result<Self> {
        let socket = UdpSocket::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, DISCOVERY_PORT)))?;
        socket.set_nonblocking(true)?;
        socket.set_broadcast(true)?;
        let now = Instant::now();
        Ok(Self {
            socket,
            identity,
            pending: HashMap::new(),
            seen_queries: HashMap::new(),
            seen_responses: HashMap::new(),
            source_rates: HashMap::new(),
            next_broadcast: now,
        })
    }

    pub fn refresh(&mut self) {
        self.next_broadcast = Instant::now();
    }

    pub fn poll(
        &mut self,
        interfaces: &[InterfaceAddress],
        endpoint: Option<&LocalEndpoint>,
        visible: bool,
        now: Instant,
    ) -> Vec<Candidate> {
        self.expire(now);
        if now >= self.next_broadcast {
            self.broadcast(interfaces, now);
        }

        let mut candidates = Vec::new();
        let mut buffer = [0_u8; MAX_PACKET_BYTES + 1];
        for _ in 0..MAX_DATAGRAMS_PER_POLL {
            let (length, source) = match self.socket.recv_from(&mut buffer) {
                Ok(result) => result,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            };
            if length == 0
                || length > MAX_PACKET_BYTES
                || !matches!(source.ip(), IpAddr::V4(address) if interfaces::allowed_v4(address))
            {
                continue;
            }
            let Ok(packet) = serde_json::from_slice::<Packet>(&buffer[..length]) else {
                continue;
            };
            if !self.allow_source(source.ip(), now) {
                continue;
            }
            match packet {
                Packet::Query {
                    version,
                    nonce,
                    sender_id,
                } if version == PACKET_VERSION
                    && !nonce.is_nil()
                    && !sender_id.is_nil()
                    && sender_id != self.identity.id =>
                {
                    let key = (source.ip(), nonce);
                    if self.seen_queries.contains_key(&key) {
                        continue;
                    }
                    if self.seen_queries.len() < MAX_TRACKED_NONCES {
                        self.seen_queries.insert(key, now);
                    }
                    if visible && let Some(endpoint) = endpoint.filter(|endpoint| endpoint.port > 0)
                    {
                        self.respond(source, nonce, endpoint.port);
                    }
                }
                Packet::Response {
                    version,
                    nonce,
                    device_id,
                    port,
                    fingerprint,
                    platform,
                    kind,
                } if version == PACKET_VERSION
                    && port > 0
                    && !nonce.is_nil()
                    && !device_id.is_nil()
                    && device_id != self.identity.id
                    && fingerprint != [0; 32]
                    && valid_platform(&platform)
                    && self.pending.contains_key(&nonce)
                    && candidates.len() < MAX_CANDIDATES_PER_POLL =>
                {
                    let key = (nonce, device_id);
                    if self.seen_responses.contains_key(&key) {
                        continue;
                    }
                    if self.seen_responses.len() < MAX_TRACKED_NONCES {
                        self.seen_responses.insert(key, now);
                    }
                    let address = SocketAddr::new(source.ip(), port);
                    let short_id = device_id.simple().to_string();
                    candidates.push(Candidate {
                        fullname: format!("udp:{device_id}"),
                        advertisement: Advertisement {
                            id: device_id,
                            name: format!("Dosend-{}", &short_id[..8]),
                            platform,
                            kind,
                            protocol_major: 1,
                            fingerprint,
                        },
                        endpoints: vec![address],
                    });
                }
                _ => {}
            }
        }
        candidates
    }

    fn broadcast(&mut self, interfaces: &[InterfaceAddress], now: Instant) {
        let nonce = Uuid::new_v4();
        if self.pending.len() < 16 {
            self.pending.insert(nonce, now);
        } else if let Some(oldest) = self
            .pending
            .iter()
            .min_by_key(|(_, created)| **created)
            .map(|(nonce, _)| *nonce)
        {
            self.pending.remove(&oldest);
            self.pending.insert(nonce, now);
        }
        let query = Packet::Query {
            version: PACKET_VERSION,
            nonce,
            sender_id: self.identity.id,
        };
        let Ok(bytes) = serde_json::to_vec(&query) else {
            return;
        };
        let mut destinations = Vec::with_capacity(interfaces.len() + 1);
        destinations.push(Ipv4Addr::BROADCAST);
        for interface in interfaces {
            if interface.point_to_point {
                continue;
            }
            if let Some(broadcast) = interface
                .broadcast
                .filter(|value| interfaces::allowed_v4(*value) && *value != Ipv4Addr::BROADCAST)
            {
                destinations.push(broadcast);
            }
        }
        destinations.sort_unstable();
        destinations.dedup();
        for address in destinations {
            let _ = self
                .socket
                .send_to(&bytes, SocketAddr::from((address, DISCOVERY_PORT)));
        }
        let jitter = u64::from(nonce.as_bytes()[0]) % (MAX_JITTER.as_secs() + 1);
        self.next_broadcast = now + BROADCAST_INTERVAL + Duration::from_secs(jitter);
    }

    fn respond(&self, destination: SocketAddr, nonce: Uuid, port: u16) {
        let response = Packet::Response {
            version: PACKET_VERSION,
            nonce,
            device_id: self.identity.id,
            port,
            fingerprint: self.identity.fingerprint,
            platform: self.identity.platform.to_owned(),
            kind: self.identity.kind,
        };
        if let Ok(bytes) = serde_json::to_vec(&response)
            && bytes.len() <= MAX_PACKET_BYTES
        {
            let _ = self.socket.send_to(&bytes, destination);
        }
    }

    fn allow_source(&mut self, source: IpAddr, now: Instant) -> bool {
        if let Some(rate) = self.source_rates.get_mut(&source) {
            rate.last_seen = now;
            if now.duration_since(rate.window) >= SOURCE_WINDOW {
                rate.window = now;
                rate.count = 1;
                return true;
            }
            if rate.count >= MAX_REQUESTS_PER_SECOND {
                return false;
            }
            rate.count += 1;
            return true;
        }
        if self.source_rates.len() >= MAX_TRACKED_SOURCES {
            return false;
        }
        self.source_rates.insert(
            source,
            SourceRate {
                window: now,
                last_seen: now,
                count: 1,
            },
        );
        true
    }

    fn expire(&mut self, now: Instant) {
        self.pending
            .retain(|_, created| now.duration_since(*created) <= NONCE_RETENTION);
        self.seen_queries
            .retain(|_, seen| now.duration_since(*seen) <= NONCE_RETENTION);
        self.seen_responses
            .retain(|_, seen| now.duration_since(*seen) <= NONCE_RETENTION);
        self.source_rates
            .retain(|_, rate| now.duration_since(rate.last_seen) <= SOURCE_RETENTION);
    }
}

fn valid_platform(platform: &str) -> bool {
    matches!(
        platform.to_ascii_lowercase().as_str(),
        "windows" | "android" | "macos" | "ios" | "linux"
    )
}

#[cfg(test)]
#[path = "udp_runtime_tests.rs"]
mod runtime_tests;

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;
    use uuid::Uuid;

    use super::{Packet, valid_platform};

    #[test]
    fn udp_messages_are_versioned_strict_and_platform_is_allowlisted() {
        let packet = Packet::Query {
            version: 1,
            nonce: Uuid::new_v4(),
            sender_id: Uuid::new_v4(),
        };
        let encoded = serde_json::to_vec(&packet).unwrap();
        assert!(serde_json::from_slice::<Packet>(&encoded).is_ok());
        assert!(serde_json::from_slice::<Packet>(
            br#"{"type":"query","version":1,"nonce":"00000000-0000-0000-0000-000000000001","sender_id":"00000000-0000-0000-0000-000000000002","path":"secret"}"#
        ).is_err());
        assert!(valid_platform("Windows"));
        assert!(!valid_platform("arbitrary"));
    }

    #[test]
    fn candidate_source_is_local_ipv4_only() {
        assert!(super::interfaces::allowed_v4(Ipv4Addr::new(
            192, 168, 1, 10
        )));
        assert!(!super::interfaces::allowed_v4(Ipv4Addr::new(8, 8, 8, 8)));
    }
}
