use uuid::Uuid;

use super::{
    CloudflareSession, FriendDevice, FriendRequest, SignalingClient, SignalingItem,
    config::CloudflareConfig,
};
use crate::{domain::request::TransferRequest, services::discovery::identity::LocalIdentity};

async fn context() -> Result<(CloudflareSession, LocalIdentity, SignalingClient), String> {
    let config = CloudflareConfig::load().map_err(str::to_owned)?;
    let identity = crate::services::discovery::tls::local_identity()
        .map_err(|_| "cloudflare_device_identity_unavailable".to_owned())?;
    let client = SignalingClient::new(&config).map_err(|error| error.0)?;
    let uid = identity.id.to_string();
    let session = match CloudflareSession::load(&uid)? {
        Some(session) => session,
        None => {
            let (registered, session) =
                client.register(&identity).await.map_err(|error| error.0)?;
            super::save_device_id(&uid, &registered.device_id, &registered.key_hash)?;
            session
        }
    };
    Ok((session, identity, client))
}

pub async fn list_friends() -> Result<Vec<FriendDevice>, String> {
    let (session, identity, client) = context().await?;
    client
        .list_friends(&session, &identity)
        .await
        .map_err(|error| error.0)
}

pub async fn list_incoming_requests() -> Result<Vec<FriendRequest>, String> {
    let (session, identity, client) = context().await?;
    client
        .list_friend_requests(&session, &identity, true)
        .await
        .map_err(|error| error.0)
}

pub async fn request_friend(device_id: String) -> Result<(), String> {
    let (session, identity, client) = context().await?;
    client
        .request_friend(&session, &identity, &device_id)
        .await
        .map_err(|error| error.0)
}

pub async fn decide_request(request_id: Uuid, accepted: bool) -> Result<(), String> {
    let (session, identity, client) = context().await?;
    client
        .decide_friend_request(&session, &identity, request_id, accepted)
        .await
        .map_err(|error| error.0)
}

pub async fn cancel_request(request_id: Uuid) -> Result<(), String> {
    let (session, identity, client) = context().await?;
    client
        .cancel_friend_request(&session, &identity, request_id)
        .await
        .map_err(|error| error.0)
}

pub async fn remove_friend(friend_uid: Uuid) -> Result<(), String> {
    let (session, identity, client) = context().await?;
    client
        .remove_friend(&session, &identity, friend_uid)
        .await
        .map_err(|error| error.0)
}

pub async fn block_device(device_uid: Uuid, blocked: bool) -> Result<(), String> {
    let (session, identity, client) = context().await?;
    client
        .block_device(&session, &identity, device_uid, blocked)
        .await
        .map_err(|error| error.0)
}

pub async fn create_transfer_request(
    request: &TransferRequest,
    device: &crate::domain::Device,
) -> Result<(), String> {
    let (session, identity, client) = context().await?;
    if identity.id != request.sender_id {
        return Err("cloudflare_device_identity_mismatch".to_owned());
    }
    let target = device
        .address
        .parse()
        .map_err(|_| "ice_remote_address_invalid")?;
    let generation = crate::services::discovery::network_generation();
    let ice = crate::services::discovery::quic::prepare_ice(
        request.request_id,
        identity.id,
        target,
        generation,
    )
    .map_err(|_| "ice_local_candidates_unavailable")?;
    super::pending::track(request.request_id)?;
    let items = request
        .items
        .iter()
        .map(|item| SignalingItem {
            id: item.id,
            name: item.name.clone(),
            kind: item.kind.clone(),
            size_bytes: item.size_bytes,
            mime_type: item.mime_type.clone(),
        })
        .collect();
    client
        .create_request(&session, &identity, request, items, &ice)
        .await
        .map(|_| ())
        .map_err(|error| {
            crate::services::discovery::quic::clear_ice(request.request_id);
            error.0
        })
}

pub async fn decide_transfer_request(request_id: Uuid, accepted: bool) -> Result<(), String> {
    let (session, identity, client) = context().await?;
    let generation = crate::services::discovery::network_generation();
    let ice = if accepted {
        Some(
            crate::services::discovery::quic::answer_ice_for_request(
                request_id,
                identity.id,
                generation,
            )
            .map_err(|_| "ice_negotiation_unavailable")?,
        )
    } else {
        crate::services::discovery::quic::clear_ice(request_id);
        None
    };
    client
        .decide_transfer_request(&session, &identity, request_id, accepted, ice.as_ref())
        .await
        .map_err(|error| {
            crate::services::discovery::quic::clear_ice(request_id);
            error.0
        })
}

pub async fn begin_ice_restart(request_id: Uuid) -> Result<Uuid, String> {
    let (session, identity, client) = context().await?;
    let ice = crate::services::discovery::quic::create_ice_restart_offer(request_id)
        .await
        .map_err(|_| "ice_restart_unavailable".to_owned())?;
    let restart_id = Uuid::new_v4();
    client
        .relay_ice_restart(&session, &identity, request_id, restart_id, "offer", &ice)
        .await
        .map_err(|error| error.0)?;
    Ok(restart_id)
}

pub async fn answer_ice_restart(
    request_id: Uuid,
    restart_id: Uuid,
    ice: &crate::services::discovery::ice::IceDescription,
) -> Result<(), String> {
    let (session, identity, client) = context().await?;
    client
        .relay_ice_restart(&session, &identity, request_id, restart_id, "answer", ice)
        .await
        .map_err(|error| error.0)
}

pub async fn cancel_transfer_request(request_id: Uuid) -> Result<(), String> {
    let (session, identity, client) = context().await?;
    match client
        .cancel_transfer_request(&session, &identity, request_id)
        .await
    {
        Ok(()) => super::pending::forget(request_id),
        Err(error) if super::pending::is_terminal(&error.0) => super::pending::forget(request_id),
        Err(error) => Err(error.0),
    }
}

pub fn has_pending_transfer_cleanup() -> bool {
    super::pending::has_pending()
}

pub fn forget_pending_transfer_request(request_id: Uuid) {
    if let Err(error) = super::pending::forget(request_id) {
        log::warn!("Could not clear completed P2P cleanup record: {error}");
    }
}

pub async fn cleanup_pending_transfer_requests() -> Result<(), String> {
    if !super::pending::has_pending() {
        return Ok(());
    }
    let (session, identity, client) = context().await?;
    super::pending::cleanup(&client, &session, &identity).await
}
