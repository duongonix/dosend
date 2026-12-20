use reqwest::Method;
use uuid::Uuid;

use super::{AckResponse, CreatedRequest, SignalingClient, SignalingError, SignalingItem};
use crate::services::cloudflare::CloudflareSession;
use crate::services::discovery::identity::LocalIdentity;

impl SignalingClient {
    pub async fn create_request(
        &self,
        session: &CloudflareSession,
        identity: &LocalIdentity,
        request: &crate::domain::request::TransferRequest,
        items: Vec<SignalingItem>,
        ice: &crate::services::discovery::ice::IceDescription,
    ) -> Result<CreatedRequest, SignalingError> {
        self.signed_json(
            Method::POST,
            "v1/requests",
            session,
            identity,
            &serde_json::json!({
                "requestId": request.request_id,
                "receiverUid": request.recipient_id,
                "senderName": identity.name,
                "senderPlatform": request.sender_platform,
                "protocolVersion": request.protocol_version,
                "itemCount": request.item_count,
                "totalSize": request.total_size,
                "requestExpiresAt": request.expires_at_unix_ms,
                "items": items,
                "senderIce": ice,
            }),
        )
        .await
    }

    pub async fn decide_transfer_request(
        &self,
        session: &CloudflareSession,
        identity: &LocalIdentity,
        request_id: Uuid,
        accepted: bool,
        ice: Option<&crate::services::discovery::ice::IceDescription>,
    ) -> Result<(), SignalingError> {
        self.signed_json::<AckResponse>(
            Method::POST,
            &format!("v1/requests/{request_id}/decision"),
            session,
            identity,
            &serde_json::json!({ "accepted": accepted, "receiverIce": ice }),
        )
        .await
        .map(|_| ())
    }

    pub async fn cancel_transfer_request(
        &self,
        session: &CloudflareSession,
        identity: &LocalIdentity,
        request_id: Uuid,
    ) -> Result<(), SignalingError> {
        self.signed_json::<AckResponse>(
            Method::POST,
            &format!("v1/requests/{request_id}/cancel"),
            session,
            identity,
            &serde_json::json!({}),
        )
        .await
        .map(|_| ())
    }

    pub async fn send_candidate(
        &self,
        session: &CloudflareSession,
        identity: &LocalIdentity,
        request_id: Uuid,
        candidate_id: &str,
        candidate: &str,
    ) -> Result<(), SignalingError> {
        self.signed_json::<AckResponse>(
            Method::POST,
            &format!("v1/requests/{request_id}/candidate"),
            session,
            identity,
            &serde_json::json!({ "candidateId": candidate_id, "candidate": candidate }),
        )
        .await
        .map(|_| ())
    }

    pub async fn relay_ice_restart(
        &self,
        session: &CloudflareSession,
        identity: &LocalIdentity,
        request_id: Uuid,
        restart_id: Uuid,
        phase: &str,
        ice: &crate::services::discovery::ice::IceDescription,
    ) -> Result<(), SignalingError> {
        if !matches!(phase, "offer" | "answer") {
            return Err(SignalingError("invalid_ice_restart_phase".to_owned()));
        }
        self.signed_json::<AckResponse>(
            Method::POST,
            &format!("v1/requests/{request_id}/ice/restart"),
            session,
            identity,
            &serde_json::json!({ "restartId": restart_id, "phase": phase, "ice": ice }),
        )
        .await
        .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn signaling_item_uses_camel_case_field_names() {
        let value = serde_json::to_value(super::super::SignalingItem {
            id: 1,
            name: "item".to_owned(),
            kind: "file".to_owned(),
            size_bytes: Some(7),
            mime_type: Some("text/plain".to_owned()),
        })
        .unwrap();

        assert_eq!(value["sizeBytes"], 7);
        assert_eq!(value["mimeType"], "text/plain");
        assert!(value.get("size_bytes").is_none());
        assert!(value.get("mime_type").is_none());
    }
}
