use std::{
    collections::{BTreeMap, HashMap, HashSet},
    net::SocketAddr,
    time::{Duration, Instant},
};

use uuid::Uuid;

use crate::domain::{ConnectionCandidate, Device, DeviceStatus, TrustState};

use super::{DiscoverySnapshot, DiscoveryStatus, LocalDevice, mdns::Candidate};

const MAX_PEERS: usize = 256;
const MAX_SOURCES_PER_PEER: usize = 8;
const MAX_CANDIDATES_PER_PEER: usize = 8;
const OBSERVATION_LIFETIME: Duration = Duration::from_secs(30);
const REPROBE_INTERVAL: Duration = Duration::from_secs(20);

struct Observation {
    candidate: Candidate,
    expires_at: Instant,
    last_probe: Option<Instant>,
}

struct VerifiedRoute {
    candidate: ConnectionCandidate,
    sources: HashSet<String>,
    expires_at: Instant,
}

struct PeerEntry {
    device: Device,
    observations: BTreeMap<String, Observation>,
    routes: HashMap<String, VerifiedRoute>,
    last_seen: Instant,
}

#[derive(Default)]
pub(crate) struct PeerRegistry {
    peers: BTreeMap<Uuid, PeerEntry>,
}

impl PeerRegistry {
    /// Records a bounded untrusted observation and asks the verifier only for new routes.
    pub fn observe(&mut self, candidate: Candidate, now: Instant) -> bool {
        let id = candidate.advertisement.id;
        let source = candidate.fullname.clone();
        let endpoints = advertised_endpoints(&candidate);

        if let Some(entry) = self.peers.get_mut(&id) {
            if entry.device.fingerprint != candidate.advertisement.fingerprint {
                entry.device.available = false;
                entry.device.status = DeviceStatus::Conflict;
                entry.device.trust = TrustState::IdentityChanged;
                entry.device.connection_candidates.clear();
                entry.observations.remove(&source);
                return false;
            }
            if !entry.observations.contains_key(&source)
                && entry.observations.len() >= MAX_SOURCES_PER_PEER
            {
                return false;
            }
            if let Some(previous) = entry.observations.remove(&source) {
                let previous_endpoints = advertised_endpoints(&previous.candidate);
                for address in previous_endpoints.difference(&endpoints) {
                    remove_source(entry, address, &source);
                }
            }
            for address in &endpoints {
                if let Some(route) = entry.routes.get_mut(address) {
                    route.sources.insert(source.clone());
                    route.expires_at = now + OBSERVATION_LIFETIME;
                }
            }
            entry.observations.insert(
                source,
                Observation {
                    candidate: candidate.clone(),
                    expires_at: now + OBSERVATION_LIFETIME,
                    last_probe: None,
                },
            );
            entry.last_seen = now;
            let needs_probe = endpoints
                .iter()
                .any(|address| !entry.routes.contains_key(address));
            sync_routes(entry);
            if !entry.device.available && entry.device.status == DeviceStatus::Offline {
                entry.device.status = DeviceStatus::Verifying;
            }
            needs_probe
        } else {
            if self.peers.len() >= MAX_PEERS {
                self.evict_oldest_untrusted();
            }
            if self.peers.len() >= MAX_PEERS || endpoints.is_empty() {
                return false;
            }
            let Some(address) = candidate
                .endpoints
                .iter()
                .take(MAX_CANDIDATES_PER_PEER)
                .find(|endpoint| endpoint.port() > 0)
                .copied()
            else {
                return false;
            };
            self.peers.insert(
                id,
                PeerEntry {
                    device: Device {
                        id,
                        name: candidate.advertisement.name.clone(),
                        platform: candidate.advertisement.platform.clone(),
                        address: format_endpoint(address),
                        kind: candidate.advertisement.kind,
                        available: false,
                        status: DeviceStatus::Verifying,
                        trust: TrustState::Unpaired,
                        fingerprint: candidate.advertisement.fingerprint,
                        connection_candidates: Vec::new(),
                    },
                    observations: BTreeMap::from([(
                        source,
                        Observation {
                            candidate,
                            expires_at: now + OBSERVATION_LIFETIME,
                            last_probe: None,
                        },
                    )]),
                    routes: HashMap::new(),
                    last_seen: now,
                },
            );
            true
        }
    }

    /// Merges only TLS-verified routes whose source still advertises the same candidate.
    pub fn verified(&mut self, service: &str, mut device: Device, now: Instant) {
        let Some(entry) = self.peers.get_mut(&device.id) else {
            return;
        };
        if entry.device.status == DeviceStatus::Conflict {
            return;
        }
        if entry.device.fingerprint != device.fingerprint {
            mark_conflict(entry);
            return;
        }
        let Some(observation) = entry.observations.get(service) else {
            return;
        };
        let advertised = advertised_endpoints(&observation.candidate);
        let verified = device
            .connection_candidates
            .iter()
            .filter(|route| advertised.contains(&route.address))
            .take(MAX_CANDIDATES_PER_PEER)
            .cloned()
            .collect::<Vec<_>>();
        let verified_addresses = verified
            .iter()
            .map(|route| route.address.clone())
            .collect::<HashSet<_>>();
        let old_routes = entry
            .routes
            .iter()
            .filter(|(_, route)| route.sources.contains(service))
            .map(|(address, _)| address.clone())
            .collect::<Vec<_>>();
        for address in old_routes {
            if !verified_addresses.contains(&address) {
                remove_source(entry, &address, service);
            }
        }
        for candidate in verified {
            if !entry.routes.contains_key(&candidate.address)
                && entry.routes.len() >= MAX_CANDIDATES_PER_PEER
            {
                continue;
            }
            let route = entry
                .routes
                .entry(candidate.address.clone())
                .or_insert_with(|| VerifiedRoute {
                    candidate: candidate.clone(),
                    sources: HashSet::new(),
                    expires_at: now + OBSERVATION_LIFETIME,
                });
            route.candidate = candidate;
            route.sources.insert(service.to_owned());
            route.expires_at = now + OBSERVATION_LIFETIME;
        }
        if let Some(observation) = entry.observations.get_mut(service) {
            observation.last_probe = Some(now);
            observation.expires_at = now + OBSERVATION_LIFETIME;
        }
        device.trust = entry.device.trust;
        entry.device.name = device.name;
        entry.device.platform = device.platform;
        entry.device.kind = device.kind;
        entry.last_seen = now;
        sync_routes(entry);
    }

    pub fn verified_manual(&mut self, source: String, device: Device, now: Instant) -> bool {
        let id = device.id;
        if let Some(entry) = self.peers.get_mut(&id) {
            if entry.device.status == DeviceStatus::Conflict {
                return false;
            }
            if entry.device.fingerprint != device.fingerprint {
                mark_conflict(entry);
                return false;
            }
            add_routes(entry, &source, &device.connection_candidates, now);
            entry.device.name = device.name;
            entry.device.platform = device.platform;
            entry.device.kind = device.kind;
            entry.last_seen = now;
            sync_routes(entry);
            return entry.device.available;
        }
        if self.peers.len() >= MAX_PEERS {
            self.evict_oldest_untrusted();
        }
        if self.peers.len() >= MAX_PEERS {
            return false;
        }
        let mut entry = PeerEntry {
            device,
            observations: BTreeMap::new(),
            routes: HashMap::new(),
            last_seen: now,
        };
        let candidates = entry.device.connection_candidates.clone();
        add_routes(&mut entry, &source, &candidates, now);
        sync_routes(&mut entry);
        let available = entry.device.available;
        self.peers.insert(id, entry);
        available
    }

    pub fn failed(
        &mut self,
        service: &str,
        id: Uuid,
        fingerprint: [u8; 32],
        status: DeviceStatus,
        now: Instant,
    ) {
        let Some(entry) = self.peers.get_mut(&id) else {
            return;
        };
        if entry.device.fingerprint != fingerprint || entry.device.status == DeviceStatus::Conflict
        {
            return;
        }
        if status == DeviceStatus::Conflict {
            mark_conflict(entry);
            return;
        }
        let failed_routes = if let Some(observation) = entry.observations.get_mut(service) {
            observation.last_probe = Some(now);
            advertised_endpoints(&observation.candidate)
        } else {
            return;
        };
        for address in failed_routes {
            remove_source(entry, &address, service);
        }
        entry.device.status = status;
        entry.last_seen = now;
        sync_routes(entry);
        if !entry.device.available {
            entry.device.status = status;
        }
    }

    pub fn remove_service(&mut self, fullname: &str, now: Instant) {
        for entry in self.peers.values_mut() {
            if let Some(observation) = entry.observations.remove(fullname) {
                for address in advertised_endpoints(&observation.candidate) {
                    remove_source(entry, &address, fullname);
                }
                sync_routes(entry);
                if !entry.device.available && entry.observations.is_empty() {
                    entry.device.status = DeviceStatus::Offline;
                }
                entry.last_seen = now;
            }
        }
    }

    pub fn set_offline(&mut self) {
        for entry in self.peers.values_mut() {
            entry.device.available = false;
            entry.device.status = DeviceStatus::Offline;
            entry.device.connection_candidates.clear();
            entry.observations.clear();
            entry.routes.clear();
        }
    }

    pub fn refresh_due(&mut self, now: Instant) -> Vec<Candidate> {
        self.peers
            .values_mut()
            .flat_map(|entry| entry.observations.values_mut())
            .filter_map(|observation| {
                if now >= observation.expires_at
                    || observation
                        .last_probe
                        .is_some_and(|last| now.duration_since(last) < REPROBE_INTERVAL)
                {
                    return None;
                }
                observation.last_probe = Some(now);
                Some(observation.candidate.clone())
            })
            .collect()
    }

    pub fn prune(&mut self, now: Instant) -> bool {
        let before = self.peers.len();
        self.peers.retain(|_, entry| {
            let expired_sources = entry
                .observations
                .iter()
                .filter(|(_, observation)| now >= observation.expires_at)
                .map(|(source, _)| source.clone())
                .collect::<HashSet<_>>();
            entry
                .observations
                .retain(|_, observation| now < observation.expires_at);
            entry.routes.retain(|_, route| {
                route
                    .sources
                    .retain(|source| !expired_sources.contains(source));
                now < route.expires_at && !route.sources.is_empty()
            });
            sync_routes(entry);
            !entry.observations.is_empty() || !entry.routes.is_empty()
        });
        before != self.peers.len()
    }

    pub fn snapshot(&self, status: DiscoveryStatus, local: LocalDevice) -> DiscoverySnapshot {
        let mut devices = self
            .peers
            .values()
            .map(|entry| entry.device.clone())
            .collect::<Vec<_>>();
        devices.sort_by(|left, right| {
            right
                .available
                .cmp(&left.available)
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
                .then_with(|| left.id.cmp(&right.id))
        });
        DiscoverySnapshot {
            devices,
            status,
            preview: false,
            local,
        }
    }

    fn evict_oldest_untrusted(&mut self) {
        if let Some(id) = self
            .peers
            .iter()
            .filter(|(_, entry)| entry.device.trust == TrustState::Unpaired)
            .min_by_key(|(_, entry)| entry.last_seen)
            .map(|(id, _)| *id)
        {
            self.peers.remove(&id);
        }
    }
}

fn add_routes(
    entry: &mut PeerEntry,
    source: &str,
    candidates: &[ConnectionCandidate],
    now: Instant,
) {
    for candidate in candidates.iter().take(MAX_CANDIDATES_PER_PEER) {
        if candidate.address.parse::<SocketAddr>().is_err() {
            continue;
        }
        if !entry.routes.contains_key(&candidate.address)
            && entry.routes.len() >= MAX_CANDIDATES_PER_PEER
        {
            continue;
        }
        let route = entry
            .routes
            .entry(candidate.address.clone())
            .or_insert_with(|| VerifiedRoute {
                candidate: candidate.clone(),
                sources: HashSet::new(),
                expires_at: now + OBSERVATION_LIFETIME,
            });
        route.candidate = candidate.clone();
        route.sources.insert(source.to_owned());
        route.expires_at = now + OBSERVATION_LIFETIME;
    }
}

fn remove_source(entry: &mut PeerEntry, address: &str, source: &str) {
    if let Some(route) = entry.routes.get_mut(address) {
        route.sources.remove(source);
        if route.sources.is_empty() {
            entry.routes.remove(address);
        }
    }
}

fn mark_conflict(entry: &mut PeerEntry) {
    entry.device.available = false;
    entry.device.status = DeviceStatus::Conflict;
    entry.device.trust = TrustState::IdentityChanged;
    entry.device.connection_candidates.clear();
}

fn sync_routes(entry: &mut PeerEntry) {
    if entry.device.status == DeviceStatus::Conflict {
        entry.device.available = false;
        entry.device.connection_candidates.clear();
        return;
    }
    let mut routes = entry
        .routes
        .values()
        .map(|route| route.candidate.clone())
        .collect::<Vec<_>>();
    routes.sort_by(|left, right| {
        left.verified_latency_ms
            .cmp(&right.verified_latency_ms)
            .then_with(|| left.address.cmp(&right.address))
    });
    routes.truncate(MAX_CANDIDATES_PER_PEER);
    entry.device.connection_candidates = routes;
    if let Some(primary) = entry.device.connection_candidates.first() {
        entry.device.address = primary.address.clone();
        entry.device.available = true;
        entry.device.status = DeviceStatus::Online;
    } else {
        entry.device.available = false;
        if entry.observations.is_empty() {
            entry.device.status = DeviceStatus::Offline;
        }
    }
}

fn advertised_endpoints(candidate: &Candidate) -> HashSet<String> {
    candidate
        .endpoints
        .iter()
        .take(MAX_CANDIDATES_PER_PEER)
        .filter(|endpoint| endpoint.port() > 0)
        .map(|endpoint| format_endpoint(*endpoint))
        .collect()
}

pub(crate) fn format_endpoint(endpoint: SocketAddr) -> String {
    match endpoint {
        SocketAddr::V6(address) if address.scope_id() > 0 => {
            format!(
                "[{}%{}]:{}",
                address.ip(),
                address.scope_id(),
                address.port()
            )
        }
        SocketAddr::V6(address) => format!("[{}]:{}", address.ip(), address.port()),
        SocketAddr::V4(address) => format!("{}:{}", address.ip(), address.port()),
    }
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
