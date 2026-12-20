//! Sender-side recovery records; source references stay local and credentials are encrypted.
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    domain::{
        Device,
        request::TransferRequest,
        send::{ItemId, MetadataState, PayloadKind, PayloadSource, SelectedItem},
    },
    services::requests::Attempt,
};

const RETENTION_MS: u64 = 7 * 24 * 60 * 60 * 1000;

#[derive(Serialize, Deserialize)]
struct StoredAttempt {
    schema: u8,
    expires_at_ms: u64,
    request: TransferRequest,
    device: Device,
    sources: Vec<SourceReference>,
    save_history: bool,
    #[serde(default)]
    require_quic: bool,
}

#[derive(Serialize, Deserialize)]
enum SourceReference {
    Path(PathBuf),
    AndroidUri { uri: String, persisted_read: bool },
    Text(String),
}

pub(crate) fn save(attempt: &Attempt) -> Result<(), String> {
    if attempt.request.recipient_id != attempt.device.id
        || attempt.request.items.len() != attempt.sources.len()
        || attempt.device.fingerprint == [0; 32]
    {
        return Err("transfer recovery manifest mismatch".into());
    }
    let sources = attempt
        .sources
        .iter()
        .map(|item| match &item.source {
            PayloadSource::LocalPath(path) => SourceReference::Path(path.clone()),
            PayloadSource::AndroidContentUri {
                uri,
                persisted_read,
            } => SourceReference::AndroidUri {
                uri: uri.clone(),
                persisted_read: *persisted_read,
            },
            PayloadSource::Text(value) => SourceReference::Text(value.clone()),
        })
        .collect();
    let record = StoredAttempt {
        schema: 1,
        expires_at_ms: crate::services::requests::now_ms().saturating_add(RETENTION_MS),
        request: attempt.request.clone(),
        device: attempt.device.clone(),
        sources,
        save_history: attempt.save_history,
        require_quic: attempt.require_quic,
    };
    super::persistence::save("outgoing", &attempt.request.request_id.to_string(), &record)
}

pub(crate) fn load() -> Vec<Attempt> {
    let now = crate::services::requests::now_ms();
    let Some(local_id) = super::persistence::local_identity_id() else {
        return Vec::new();
    };
    super::persistence::load_all::<StoredAttempt>("outgoing")
        .into_iter()
        .filter_map(|(key, record)| {
            let id = Uuid::parse_str(&key).ok()?;
            if record.schema != 1
                || record.expires_at_ms <= now
                || record.request.request_id != id
                || record.request.recipient_id != record.device.id
                || record.request.items.len() != record.sources.len()
                || local_id != record.request.sender_id
            {
                super::persistence::remove("outgoing", &key);
                return None;
            }
            let sources = record
                .request
                .items
                .iter()
                .zip(record.sources)
                .map(|(item, source)| {
                    let (source, extension) = match source {
                        SourceReference::Path(path) => {
                            let extension = path
                                .extension()
                                .map(|value| value.to_string_lossy().into_owned());
                            (PayloadSource::LocalPath(path), extension)
                        }
                        SourceReference::AndroidUri {
                            uri,
                            persisted_read,
                        } => (
                            PayloadSource::AndroidContentUri {
                                uri,
                                persisted_read,
                            },
                            None,
                        ),
                        SourceReference::Text(value) => (PayloadSource::Text(value), None),
                    };
                    SelectedItem {
                        id: ItemId(item.id),
                        source,
                        display_name: item.name.clone(),
                        kind: if item.kind == "directory" {
                            PayloadKind::Directory
                        } else {
                            PayloadKind::from_extension(extension.as_deref(), false)
                        },
                        extension,
                        size_bytes: item.size_bytes,
                        mime_type: item.mime_type.clone(),
                        metadata_state: MetadataState::Ready,
                    }
                })
                .collect();
            Some(Attempt {
                request: record.request,
                device: record.device,
                sources,
                save_history: record.save_history,
                require_quic: record.require_quic,
            })
        })
        .collect()
}

pub(crate) fn remove(id: Uuid) {
    super::persistence::remove("outgoing", &id.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{
        DeviceKind, DeviceStatus, TrustState, request::RequestItem, request::VERSION,
        send::PayloadKind,
    };

    #[test]
    fn encrypted_recovery_record_restores_local_source_and_pinned_peer() {
        let identity =
            crate::services::discovery::identity::LocalIdentity::load_or_create("test").unwrap();
        let recipient = Uuid::new_v4();
        let request = TransferRequest {
            protocol_version: VERSION,
            request_id: Uuid::new_v4(),
            response_token: Uuid::new_v4(),
            sender_id: identity.id,
            sender_name: "Windows sender".into(),
            sender_platform: "Windows".into(),
            recipient_id: recipient,
            items: vec![RequestItem {
                id: 12,
                name: "report.txt".into(),
                kind: "document".into(),
                size_bytes: Some(5),
                mime_type: Some("text/plain".into()),
            }],
            item_count: 1,
            total_size: Some(5),
            expires_at_unix_ms: crate::services::requests::now_ms() + 60_000,
        };
        let item = SelectedItem {
            id: ItemId(12),
            source: PayloadSource::LocalPath(PathBuf::from("C:/transfer/report.txt")),
            display_name: "report.txt".into(),
            kind: PayloadKind::Document,
            extension: Some("txt".into()),
            size_bytes: Some(5),
            mime_type: Some("text/plain".into()),
            metadata_state: MetadataState::Ready,
        };
        let attempt = Attempt {
            request: request.clone(),
            device: Device {
                id: recipient,
                name: "Android peer".into(),
                platform: "Android".into(),
                address: "127.0.0.1:53318".into(),
                kind: DeviceKind::Phone,
                available: true,
                status: DeviceStatus::Online,
                trust: TrustState::Trusted,
                connection_candidates: vec![crate::domain::ConnectionCandidate {
                    address: "127.0.0.1:53318".into(),
                    method: crate::domain::ConnectivityMethod::LocalNetwork,
                    verified_latency_ms: 1,
                }],
                fingerprint: [9; 32],
            },
            sources: vec![item],
            save_history: true,
            require_quic: false,
        };
        save(&attempt).unwrap();
        let restored = load()
            .into_iter()
            .find(|entry| entry.request.request_id == request.request_id)
            .unwrap();
        assert_eq!(restored, attempt);
        remove(request.request_id);
    }
}
