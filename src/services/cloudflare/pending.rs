use nsh_core::storage::Storage;
use uuid::Uuid;

use super::{CloudflareSession, SignalingClient};
use crate::services::discovery::identity::LocalIdentity;

const STORAGE_KEY: &str = "dosend.p2p.pending_cleanup.v1";
const MAX_PENDING_REQUESTS: usize = 128;

pub(super) fn has_pending() -> bool {
    load().map(|ids| !ids.is_empty()).unwrap_or(true)
}

pub(super) fn track(request_id: Uuid) -> Result<(), String> {
    let mut ids = load()?;
    if ids.contains(&request_id) {
        return Ok(());
    }
    if ids.len() >= MAX_PENDING_REQUESTS {
        return Err("p2p_cleanup_queue_full".to_owned());
    }
    ids.push(request_id);
    save(&ids)
}

pub(super) fn forget(request_id: Uuid) -> Result<(), String> {
    let mut ids = load()?;
    ids.retain(|id| *id != request_id);
    save(&ids)
}

pub(super) async fn cleanup(
    client: &SignalingClient,
    session: &CloudflareSession,
    identity: &LocalIdentity,
) -> Result<(), String> {
    for request_id in load()? {
        match client
            .cancel_transfer_request(session, identity, request_id)
            .await
        {
            Ok(()) => forget(request_id)?,
            Err(error) if is_terminal(&error.0) => forget(request_id)?,
            Err(error) => return Err(error.0),
        }
    }
    Ok(())
}

pub(super) fn is_terminal(error: &str) -> bool {
    matches!(
        error,
        "session_expired" | "invalid_transition" | "not_sender"
    )
}

fn load() -> Result<Vec<Uuid>, String> {
    let Some(value) = Storage::get_item(STORAGE_KEY) else {
        return Ok(Vec::new());
    };
    match serde_json::from_str::<Vec<Uuid>>(&value) {
        Ok(ids) if ids.len() <= MAX_PENDING_REQUESTS => Ok(ids),
        _ => {
            log::warn!("Discarding an invalid local P2P cleanup queue");
            Storage::set_item(STORAGE_KEY, "[]".to_owned())
                .map_err(|error| format!("p2p_cleanup_storage:{error}"))?;
            Ok(Vec::new())
        }
    }
}

fn save(ids: &[Uuid]) -> Result<(), String> {
    let value = serde_json::to_string(ids).map_err(|_| "p2p_cleanup_storage_invalid".to_owned())?;
    Storage::set_item(STORAGE_KEY, value).map_err(|error| format!("p2p_cleanup_storage:{error}"))
}
