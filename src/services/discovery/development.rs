//! Explicit debug-only routes for peers behind emulator NAT or a local test tunnel.
use std::{collections::BTreeMap, net::SocketAddr};
use uuid::Uuid;

use super::mdns::Candidate;

const MAX_ROUTES: usize = 8;
const MAX_CONFIG_BYTES: usize = 1024;

/// Changes only the route. The normal TLS probe still verifies the advertised ID and pin.
pub(super) fn prepare(candidate: Candidate) -> Candidate {
    prepare_with(
        candidate,
        &std::env::var("DOSEND_DEV_ROUTES").unwrap_or_default(),
    )
}

pub(super) fn prepare_with(mut candidate: Candidate, config: &str) -> Candidate {
    if let Some(endpoint) = route(config, candidate.advertisement.id) {
        candidate.endpoints.retain(|address| *address != endpoint);
        candidate.endpoints.insert(0, endpoint);
    }
    candidate
}

pub(super) fn route(config: &str, id: Uuid) -> Option<SocketAddr> {
    let routes = parse(config)?;
    routes.get(&id).copied()
}

// Reject the entire configuration on errors; never silently use a partially parsed route map.
fn parse(config: &str) -> Option<BTreeMap<Uuid, SocketAddr>> {
    if config.len() > MAX_CONFIG_BYTES {
        return None;
    }
    let mut routes = BTreeMap::new();
    for entry in config.split(';') {
        let (id, endpoint) = entry.trim().split_once('=')?;
        let id: Uuid = id.trim().parse().ok()?;
        let endpoint: SocketAddr = endpoint.trim().parse().ok()?;
        if id.is_nil()
            || !endpoint.ip().is_loopback()
            || endpoint.port() == 0
            || routes.insert(id, endpoint).is_some()
            || routes.len() > MAX_ROUTES
        {
            return None;
        }
    }
    Some(routes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_are_explicit_bounded_and_loopback_only() {
        let id = Uuid::from_u128(1);
        let config = format!("{id}=127.0.0.1:53328;{}=[::1]:53329", Uuid::from_u128(2));
        assert_eq!(route(&config, id).unwrap().port(), 53328);
        assert!(route(&config, Uuid::from_u128(3)).is_none());
        for endpoint in [
            "192.168.1.5:53318",
            "0.0.0.0:53328",
            "[::]:53328",
            "localhost:53328",
            "127.0.0.1:0",
            "127.0.0.1",
            "https://127.0.0.1:53328",
        ] {
            assert!(parse(&format!("{id}={endpoint}")).is_none(), "{endpoint}");
        }
        for config in [
            String::new(),
            "invalid".into(),
            format!("{}=127.0.0.1:53328", Uuid::nil()),
            format!("{id}=127.0.0.1:53328;{id}=127.0.0.1:53329"),
            format!("{id}=127.0.0.1:53328;invalid"),
            " ".repeat(MAX_CONFIG_BYTES + 1),
            (1..=9)
                .map(|id| format!("{}=127.0.0.1:53328", Uuid::from_u128(id)))
                .collect::<Vec<_>>()
                .join(";"),
        ] {
            assert!(parse(&config).is_none());
        }
    }
}
