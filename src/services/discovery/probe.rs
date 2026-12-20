use std::{net::SocketAddr, sync::mpsc, thread};

use crate::domain::{ConnectionCandidate, ConnectivityMethod, Device};

use super::{
    mdns::Candidate,
    tls::{self, ProbeError},
};

const MAX_ENDPOINTS: usize = 8;
const ENDPOINTS_PER_WORKER: usize = 2;

/// Probe a bounded set of routes and retain only endpoints that prove the same pinned identity.
pub(super) fn candidate(candidate: &Candidate) -> Result<Device, ProbeError> {
    let endpoints = candidate
        .endpoints
        .iter()
        .take(MAX_ENDPOINTS)
        .copied()
        .collect::<Vec<_>>();
    if endpoints.is_empty() {
        return Err(ProbeError::Unreachable);
    }
    let (tx, rx) = mpsc::channel();
    thread::scope(|scope| {
        for group in endpoints.chunks(ENDPOINTS_PER_WORKER) {
            let worker_tx = tx.clone();
            let advertisement = &candidate.advertisement;
            let worker = thread::Builder::new()
                .name("dosend-route-probe".to_owned())
                .spawn_scoped(scope, move || {
                    for address in group {
                        let result = tls::probe(
                            *address,
                            Some(advertisement.fingerprint),
                            Some(advertisement),
                        );
                        let _ = worker_tx.send((*address, result));
                    }
                });
            if worker.is_err() {
                // If a bounded helper thread cannot be created, probe its small group here.
                for address in group {
                    let result = tls::probe(
                        *address,
                        Some(advertisement.fingerprint),
                        Some(advertisement),
                    );
                    let _ = tx.send((*address, result));
                }
            }
        }
        drop(tx);
        rx.into_iter().collect::<Vec<_>>()
    })
    .into_iter()
    .try_fold(
        (None::<(u64, Device)>, Vec::<ConnectionCandidate>::new()),
        |(best, mut verified), (_address, result)| match result {
            Ok(device) => {
                let latency = device
                    .connection_candidates
                    .first()
                    .map_or(u64::MAX, |route| route.verified_latency_ms);
                verified.extend(device.connection_candidates.iter().cloned());
                let best = match best {
                    Some((best_latency, current)) if best_latency <= latency => {
                        Some((best_latency, current))
                    }
                    _ => Some((latency, device)),
                };
                Ok((best, verified))
            }
            Err(ProbeError::Timeout | ProbeError::Unreachable) => Ok((best, verified)),
            Err(error) => Err(error),
        },
    )
    .and_then(|(best, mut verified)| {
        let (_, mut device) = best.ok_or(ProbeError::Unreachable)?;
        verified.sort_by(|left, right| {
            left.verified_latency_ms
                .cmp(&right.verified_latency_ms)
                .then_with(|| left.address.cmp(&right.address))
        });
        verified.dedup_by(|left, right| left.address == right.address);
        verified.truncate(MAX_ENDPOINTS);
        if let Some(preferred) = verified.first() {
            device.address = preferred.address.clone();
        }
        // Endpoint source addresses are already constrained by discovery providers; this
        // final check excludes invalid socket literals and port zero before publication.
        verified.retain(|route| {
            route
                .address
                .parse::<SocketAddr>()
                .is_ok_and(|value| value.port() > 0)
        });
        device.connection_candidates = verified
            .into_iter()
            .map(|route| ConnectionCandidate {
                address: route.address,
                method: if candidate.fullname.starts_with("wifi-direct:") {
                    ConnectivityMethod::WifiDirect
                } else {
                    ConnectivityMethod::LocalNetwork
                },
                verified_latency_ms: route.verified_latency_ms,
            })
            .collect();
        Ok(device)
    })
}
