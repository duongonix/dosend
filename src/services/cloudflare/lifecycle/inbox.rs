use uuid::Uuid;

use crate::domain::request::{RequestItem, TransferRequest, VERSION};

use super::SignaledTransferRequest;

pub(super) fn transfer_cancellations(event: &super::super::InboxEvent) -> Vec<Uuid> {
    if !matches!(event.event.as_str(), "put" | "patch") {
        return Vec::new();
    }
    let Ok(root) = serde_json::from_str::<serde_json::Value>(&event.data) else {
        return Vec::new();
    };
    let Some(data) = root.get("data") else {
        return Vec::new();
    };
    let entries = if data.get("type").is_some() {
        vec![data]
    } else {
        data.as_object()
            .map(|records| records.values().collect::<Vec<_>>())
            .unwrap_or_else(|| vec![data])
    };
    entries
        .into_iter()
        .filter_map(|record| {
            if record.get("type")?.as_str()? != "cancelled"
                || record.get("expiresAt")?.as_u64()? <= crate::services::requests::now_ms()
            {
                return None;
            }
            Uuid::parse_str(record.get("requestId")?.as_str()?).ok()
        })
        .collect()
}

pub(super) fn transfer_requests(event: &super::super::InboxEvent) -> Vec<SignaledTransferRequest> {
    let Some(entries) = records(event) else {
        return Vec::new();
    };
    entries
        .into_iter()
        .filter_map(|record| {
            if record.get("type")?.as_str()? != "request"
                || record.get("expiresAt")?.as_u64()? <= crate::services::requests::now_ms()
            {
                return None;
            }
            let request_id = Uuid::parse_str(record.get("id")?.as_str()?).ok()?;
            let sender_id = Uuid::parse_str(record.get("senderUid")?.as_str()?).ok()?;
            let recipient_id = Uuid::parse_str(record.get("receiverUid")?.as_str()?).ok()?;
            let sender_fingerprint =
                decode_fingerprint(record.get("senderFingerprint")?.as_str()?)?;
            let items = record
                .get("items")?
                .as_array()?
                .iter()
                .map(|item| {
                    Some(RequestItem {
                        id: item.get("id")?.as_u64()?,
                        name: item.get("name")?.as_str()?.to_owned(),
                        kind: item.get("kind")?.as_str()?.to_owned(),
                        size_bytes: item.get("sizeBytes")?.as_u64(),
                        mime_type: item.get("mimeType")?.as_str().map(str::to_owned),
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            let total_size = record.get("totalSize")?.as_u64();
            let request = TransferRequest {
                protocol_version: u16::try_from(record.get("protocolVersion")?.as_u64()?).ok()?,
                request_id,
                // This local preview token is never sent through Cloudflare; the authenticated
                // direct request replaces it before any file upload is authorized.
                response_token: Uuid::new_v4(),
                sender_id,
                sender_name: record.get("senderName")?.as_str()?.to_owned(),
                sender_platform: record.get("senderPlatform")?.as_str()?.to_owned(),
                recipient_id,
                item_count: usize::try_from(record.get("itemCount")?.as_u64()?).ok()?,
                items,
                total_size,
                expires_at_unix_ms: record.get("requestExpiresAt")?.as_u64()?,
            };
            if request.protocol_version != VERSION
                || request
                    .validate(recipient_id, crate::services::requests::now_ms())
                    .is_err()
            {
                return None;
            }
            let sender_ice = parse_ice_description(record.get("senderIce")?)?;
            Some(SignaledTransferRequest {
                request,
                sender_fingerprint,
                sender_ice,
            })
        })
        .collect()
}

pub(super) fn transfer_decisions(
    event: &super::super::InboxEvent,
) -> Vec<(
    Uuid,
    bool,
    Option<crate::services::discovery::ice::IceDescription>,
)> {
    let Some(entries) = records(event) else {
        return Vec::new();
    };
    entries
        .into_iter()
        .filter_map(|record| {
            let accepted = match record.get("type")?.as_str()? {
                "accepted" => true,
                "rejected" => false,
                _ => return None,
            };
            if record.get("expiresAt")?.as_u64()? <= crate::services::requests::now_ms() {
                return None;
            }
            let ice = if accepted {
                Some(parse_ice_description(record.get("receiverIce")?)?)
            } else {
                None
            };
            Some((
                Uuid::parse_str(record.get("requestId")?.as_str()?).ok()?,
                accepted,
                ice,
            ))
        })
        .collect()
}

fn records(event: &super::super::InboxEvent) -> Option<Vec<serde_json::Value>> {
    if !matches!(event.event.as_str(), "put" | "patch") {
        return None;
    }
    let root = serde_json::from_str::<serde_json::Value>(&event.data).ok()?;
    let data = root.get("data")?;
    Some(if data.get("type").is_some() {
        vec![data.clone()]
    } else {
        data.as_object()
            .map(|records| records.values().cloned().collect::<Vec<_>>())
            .unwrap_or_else(|| vec![data.clone()])
    })
}

pub(super) fn peer_signals(
    event: &super::super::InboxEvent,
) -> Vec<super::CloudflareRuntimeStatus> {
    if !matches!(event.event.as_str(), "put" | "patch") {
        return Vec::new();
    }
    let Ok(root) = serde_json::from_str::<serde_json::Value>(&event.data) else {
        return Vec::new();
    };
    let Some(data) = root.get("data") else {
        return Vec::new();
    };
    let entries = if data.get("type").is_some() {
        vec![data]
    } else {
        data.as_object()
            .map(|records| records.values().collect::<Vec<_>>())
            .unwrap_or_else(|| vec![data])
    };
    entries
        .into_iter()
        .filter_map(|record| {
            if record.get("type")?.as_str()? != "request"
                || record.get("expiresAt")?.as_u64()? <= crate::services::requests::now_ms()
            {
                return None;
            }
            let request_id = Uuid::parse_str(record.get("id")?.as_str()?).ok()?;
            let sender_uid = Uuid::parse_str(record.get("senderUid")?.as_str()?).ok()?;
            let sender_fingerprint =
                decode_fingerprint(record.get("senderFingerprint")?.as_str()?)?;
            let ice = parse_ice_description(record.get("senderIce")?)?;
            Some(super::CloudflareRuntimeStatus::PeerSignal {
                request_id,
                sender_uid,
                sender_fingerprint,
                ice,
            })
        })
        .collect()
}

pub(super) fn ice_restart_signals(
    event: &super::super::InboxEvent,
) -> Vec<super::CloudflareRuntimeStatus> {
    records(event)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|record| {
            if record.get("expiresAt")?.as_u64()? <= crate::services::requests::now_ms() {
                return None;
            }
            let request_id = Uuid::parse_str(record.get("requestId")?.as_str()?).ok()?;
            let restart_id = Uuid::parse_str(record.get("restartId")?.as_str()?).ok()?;
            let ice = parse_ice_description(record.get("ice")?)?;
            match record.get("type")?.as_str()? {
                "ice_restart_offer" => Some(super::CloudflareRuntimeStatus::IceRestartOffer {
                    request_id,
                    restart_id,
                    ice,
                }),
                "ice_restart_answer" => Some(super::CloudflareRuntimeStatus::IceRestartAnswer {
                    request_id,
                    restart_id,
                    ice,
                }),
                _ => None,
            }
        })
        .collect()
}

fn parse_ice_description(
    value: &serde_json::Value,
) -> Option<crate::services::discovery::ice::IceDescription> {
    let description: crate::services::discovery::ice::IceDescription =
        serde_json::from_value(value.clone()).ok()?;
    description.validate().ok()?;
    Some(description)
}

fn decode_fingerprint(value: &str) -> Option<[u8; 32]> {
    if value.len() != 64 {
        return None;
    }
    let mut fingerprint = [0_u8; 32];
    for (index, byte) in fingerprint.iter_mut().enumerate() {
        *byte = u8::from_str_radix(value.get(index * 2..index * 2 + 2)?, 16).ok()?;
    }
    Some(fingerprint)
}

#[cfg(test)]
mod tests {
    use super::{peer_signals, transfer_cancellations};
    use crate::services::cloudflare::{CloudflareRuntimeStatus, InboxEvent};
    use serde_json::json;
    use uuid::Uuid;

    #[test]
    fn inbox_request_is_parsed_into_a_bounded_authenticated_peer_signal() {
        let request_id = Uuid::new_v4();
        let sender_uid = Uuid::new_v4();
        let event = InboxEvent {
            event: "put".to_owned(),
            id: None,
            data: json!({
                "path": format!("/{request_id}"),
                "data": {
                    "type": "request",
                    "id": request_id,
                    "senderUid": sender_uid,
                    "senderFingerprint": "ab".repeat(32),
                    "senderIce": {
                        "usernameFragment": "ufrag1234",
                        "password": "abcdefghijklmnopqrstuv",
                        "candidates": ["1 1 udp 2130706431 8.8.8.8 53318 typ host"]
                    },
                    "expiresAt": crate::services::requests::now_ms() + 30000
                }
            })
            .to_string(),
        };
        assert_eq!(
            peer_signals(&event),
            vec![CloudflareRuntimeStatus::PeerSignal {
                request_id,
                sender_uid,
                sender_fingerprint: [0xab; 32],
                ice: crate::services::discovery::ice::IceDescription {
                    username_fragment: "ufrag1234".to_owned(),
                    password: "abcdefghijklmnopqrstuv".to_owned(),
                    candidates: vec!["1 1 udp 2130706431 8.8.8.8 53318 typ host".to_owned()],
                },
            }]
        );
    }

    #[test]
    fn expired_or_wrong_type_inbox_records_are_ignored() {
        let request_id = Uuid::new_v4();
        let event = InboxEvent {
            event: "put".to_owned(),
            id: None,
            data: json!({
                "path": "/event",
                "data": {
                    "type": "request",
                    "id": request_id,
                    "senderUid": Uuid::new_v4(),
                    "senderFingerprint": "ab".repeat(32),
                    "senderCandidates": ["candidate:1 1 UDP 1 8.8.8.8 53318 typ srflx"],
                    "expiresAt": 1
                }
            })
            .to_string(),
        };
        assert!(peer_signals(&event).is_empty());
        assert!(transfer_cancellations(&event).is_empty());
    }

    #[test]
    fn cancellation_event_uses_the_original_request_identifier() {
        let request_id = Uuid::new_v4();
        let event = InboxEvent {
            event: "put".to_owned(),
            id: None,
            data: json!({
                "path": "/event",
                "data": {
                    "type": "cancelled",
                    "requestId": request_id,
                    "expiresAt": crate::services::requests::now_ms() + 30000
                }
            })
            .to_string(),
        };
        assert_eq!(transfer_cancellations(&event), vec![request_id]);
    }
}
