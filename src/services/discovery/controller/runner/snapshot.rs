use std::sync::mpsc::SyncSender;

use super::super::super::{
    DiscoverySnapshot, DiscoveryStatus, LocalDevice, identity::LocalIdentity,
    registry::PeerRegistry, server::LocalServer,
};
use super::super::Update;
use std::time::Instant;

pub(super) struct Iteration<'a> {
    pub(super) status: &'a mut DiscoveryStatus,
    pub(super) started: Instant,
    pub(super) startup_error: Option<&'a str>,
    pub(super) registry: &'a mut PeerRegistry,
    pub(super) now: Instant,
    pub(super) dirty: &'a mut bool,
    pub(super) identity: &'a LocalIdentity,
    pub(super) server: Option<&'a LocalServer>,
    pub(super) visible: bool,
}

pub(super) fn build_snapshot(
    identity: &LocalIdentity,
    server: Option<&LocalServer>,
    visible: bool,
    registry: &PeerRegistry,
    status: DiscoveryStatus,
) -> DiscoverySnapshot {
    let local = LocalDevice {
        id: Some(identity.id),
        name: identity.name.clone(),
        platform: identity.platform.to_owned(),
        port: server.map(|server| server.endpoint().port),
        addresses: server
            .map(|server| {
                server
                    .endpoint()
                    .addresses
                    .iter()
                    .map(ToString::to_string)
                    .collect()
            })
            .unwrap_or_default(),
        visible,
    };
    registry.snapshot(status, local)
}

pub(super) fn publish_snapshot(
    updates: &SyncSender<Update>,
    identity: &LocalIdentity,
    server: Option<&LocalServer>,
    visible: bool,
    registry: &PeerRegistry,
    status: DiscoveryStatus,
) {
    let snapshot = build_snapshot(identity, server, visible, registry, status);
    let _ = updates.send(Update::Snapshot(snapshot));
}

pub(super) fn finish_and_publish_snapshot(iteration: Iteration<'_>, updates: &SyncSender<Update>) {
    let Iteration {
        status,
        started,
        startup_error,
        registry,
        now,
        dirty,
        identity,
        server,
        visible,
    } = iteration;
    finish_iteration(status, started, startup_error, registry, now, dirty);
    if *dirty {
        publish_snapshot(updates, identity, server, visible, registry, status.clone());
        *dirty = false;
    }
}

pub(super) fn finish_iteration(
    status: &mut DiscoveryStatus,
    started: Instant,
    startup_error: Option<&str>,
    registry: &mut PeerRegistry,
    now: Instant,
    dirty: &mut bool,
) {
    if *status == DiscoveryStatus::Searching
        && started.elapsed() >= super::super::INITIAL_SEARCH_WINDOW
    {
        *status = match startup_error {
            Some(error) => DiscoveryStatus::Degraded(error.to_owned()),
            None => DiscoveryStatus::Ready,
        };
        *dirty = true;
    }
    if registry.prune(now) {
        *dirty = true;
    }
}
