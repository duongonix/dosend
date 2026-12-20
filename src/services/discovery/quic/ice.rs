use std::{io, net::SocketAddr, time::Duration};

use uuid::Uuid;

use crate::services::discovery::ice as ice_agent;

pub(crate) fn prepare_ice(
    request_id: Uuid,
    identity_id: Uuid,
    target: SocketAddr,
    generation: u64,
) -> io::Result<ice_agent::IceDescription> {
    let socket = super::ice_socket_for_identity(identity_id, target)?;
    let candidates = super::candidate_registry()
        .lock()
        .map_err(|_| io::Error::other("ICE candidate registry unavailable"))?
        .get(&identity_id)
        .cloned()
        .unwrap_or_default();
    ice_agent::prepare(request_id, socket, &candidates, generation)
}

pub(crate) fn start_ice(
    request_id: Uuid,
    remote: ice_agent::IceDescription,
    controlling: bool,
    generation: u64,
) -> io::Result<ice_agent::IceDescription> {
    ice_agent::start(request_id, remote, controlling, generation)
}

pub(crate) fn answer_ice(
    request_id: Uuid,
    identity_id: Uuid,
    remote: ice_agent::IceDescription,
    generation: u64,
) -> io::Result<ice_agent::IceDescription> {
    let target = ice_agent::first_candidate_address(&remote)?;
    let local = prepare_ice(request_id, identity_id, target, generation)?;
    start_ice(request_id, remote, false, generation)?;
    Ok(local)
}

pub(crate) fn store_remote_ice_offer(
    request_id: Uuid,
    description: ice_agent::IceDescription,
    generation: u64,
) -> io::Result<()> {
    ice_agent::store_remote_offer(request_id, description, generation)
}

pub(crate) fn answer_ice_for_request(
    request_id: Uuid,
    identity_id: Uuid,
    generation: u64,
) -> io::Result<ice_agent::IceDescription> {
    let remote = ice_agent::remote_offer(request_id, generation)?;
    answer_ice(request_id, identity_id, remote, generation)
}

pub(crate) fn wait_ice_route(
    request_id: Uuid,
    timeout: Duration,
) -> io::Result<ice_agent::IceRoute> {
    ice_agent::wait_route(request_id, timeout)
}

pub(crate) async fn create_ice_restart_offer(
    request_id: Uuid,
) -> io::Result<ice_agent::IceDescription> {
    ice_agent::create_restart_offer(request_id).await
}

pub(crate) fn apply_ice_restart(
    request_id: Uuid,
    remote: ice_agent::IceDescription,
    generate_local_credentials: bool,
) -> io::Result<ice_agent::IceDescription> {
    ice_agent::apply_restart(request_id, remote, generate_local_credentials)
}

pub(crate) fn clear_ice(request_id: Uuid) {
    ice_agent::clear(request_id);
    if let Some(restarted) = super::RESTARTED_ICE.get()
        && let Ok(mut restarted) = restarted.lock()
    {
        restarted.remove(&request_id);
    }
}

pub(crate) fn clear_all_ice() {
    ice_agent::clear_all();
    if let Some(restarted) = super::RESTARTED_ICE.get()
        && let Ok(mut restarted) = restarted.lock()
    {
        restarted.clear();
    }
}
