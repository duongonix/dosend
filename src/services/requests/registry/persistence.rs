//! Durable accepted receiver sessions. Authentication tokens are encrypted by the transfer store.
use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    domain::{
        request::{Decision, TransferRequest},
        transfer::{FileProgress, Progress, Status},
    },
    services::settings::ReceiveDestination,
};

use super::PendingRequest;

#[derive(Serialize, Deserialize)]
struct StoredSession {
    schema: u8,
    expires_at_ms: u64,
    request: TransferRequest,
    destination: ReceiveDestination,
    sender_fingerprint: [u8; 32],
    completed: Vec<u64>,
}

pub(super) fn save(entry: &PendingRequest) -> Result<(), String> {
    if entry.signaled || entry.decision != Decision::Accepted {
        return Ok(());
    }
    let remaining = entry
        .expires
        .saturating_duration_since(std::time::Instant::now());
    let record = StoredSession {
        schema: 1,
        expires_at_ms: crate::services::requests::now_ms()
            .saturating_add(remaining.as_millis().min(u64::MAX as u128) as u64),
        request: entry.request.clone(),
        destination: entry.receive_destination.clone(),
        sender_fingerprint: entry.sender_fingerprint,
        completed: entry.completed.iter().copied().collect(),
    };
    crate::services::transfer::persistence::save(
        "incoming",
        &entry.request.request_id.to_string(),
        &record,
    )
}

pub(super) fn remove(id: Uuid) {
    crate::services::transfer::persistence::remove("incoming", &id.to_string());
}

pub(super) fn restore() -> HashMap<Uuid, PendingRequest> {
    let Some(identity) = crate::services::transfer::persistence::local_identity_id() else {
        return HashMap::new();
    };
    let now = crate::services::requests::now_ms();
    let mut restored = HashMap::new();
    for (key, record) in
        crate::services::transfer::persistence::load_all::<StoredSession>("incoming")
    {
        let valid = Uuid::parse_str(&key)
            .ok()
            .filter(|id| *id == record.request.request_id)
            .filter(|_| record.schema == 1 && record.expires_at_ms > now)
            .filter(|_| record.request.recipient_id == identity)
            .filter(|_| {
                record
                    .request
                    .validate(
                        identity,
                        record.request.expires_at_unix_ms.saturating_sub(1),
                    )
                    .is_ok()
            });
        let completed = record.completed.iter().copied().collect::<HashSet<_>>();
        let ids = record
            .request
            .items
            .iter()
            .map(|item| item.id)
            .collect::<HashSet<_>>();
        if completed.len() != record.completed.len()
            || !completed.is_subset(&ids)
            || restored.len() >= 128
        {
            remove(record.request.request_id);
            continue;
        }
        let Some(id) = valid else {
            remove(record.request.request_id);
            continue;
        };
        let remaining = std::time::Duration::from_millis(record.expires_at_ms.saturating_sub(now));
        let mut progress = Progress::queued(&record.request);
        for item in &record.request.items {
            if completed.contains(&item.id) {
                progress.files.insert(
                    item.id,
                    FileProgress {
                        bytes: item.size_bytes.unwrap_or_default(),
                        speed: 0,
                        status: Status::Completed,
                    },
                );
            }
        }
        progress.status = if completed.len() == record.request.items.len() {
            Status::Completed
        } else {
            Status::Failed
        };
        progress.sequence = 1;
        restored.insert(
            id,
            PendingRequest {
                request: record.request,
                receive_destination: record.destination,
                sender_fingerprint: record.sender_fingerprint,
                signaled: false,
                expires: std::time::Instant::now() + remaining,
                decision: Decision::Accepted,
                uploading: HashSet::new(),
                completed,
                progress,
            },
        );
    }
    restored
}
