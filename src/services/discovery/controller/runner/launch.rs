use std::{collections::VecDeque, sync::mpsc::Sender};

use super::super::super::introductions::Introduction;
use super::super::super::{identity::LocalIdentity, server::LocalServer};
use super::super::probes::{ProbeJob, ProbeResult, spawn_probe};

// Keep the runner's queue, limits, and shared handles explicit at the launch boundary.
#[allow(clippy::too_many_arguments)]
pub(super) fn launch_pending_probes(
    pending: &mut VecDeque<ProbeJob>,
    active: &mut usize,
    limit: usize,
    suspended: bool,
    visible: bool,
    identity: &LocalIdentity,
    server: Option<&LocalServer>,
    updates: &Sender<ProbeResult>,
) {
    while !suspended && *active < limit {
        let Some(job) = pending.pop_front() else {
            break;
        };
        let introduction = server
            .filter(|_| visible)
            .map(|server| Introduction::local(identity, server.endpoint()));
        spawn_probe(job, updates.clone(), introduction);
        *active += 1;
    }
}
