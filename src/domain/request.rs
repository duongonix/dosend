//! Metadata-only control protocol. Storage locations and contents never enter these DTOs.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::send::{MetadataState, PayloadKind, SelectedItem, SendDraft};

#[cfg(test)]
mod tests;

pub mod decision;
pub use decision::{Decision, DecisionQuery, DecisionResponse};

pub const VERSION: u16 = 2;
pub const MAX_ITEMS: usize = 256;
pub const MAX_BODY: usize = 192 * 1024;
pub const TTL_SECS: u64 = 60;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequestItem {
    pub id: u64,
    pub name: String,
    pub kind: String,
    pub size_bytes: Option<u64>,
    pub mime_type: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransferRequest {
    pub protocol_version: u16,
    pub request_id: Uuid,
    pub response_token: Uuid,
    pub sender_id: Uuid,
    pub sender_name: String,
    pub sender_platform: String,
    pub recipient_id: Uuid,
    pub items: Vec<RequestItem>,
    pub item_count: usize,
    /// Sum of known sizes; None if any size is unavailable.
    pub total_size: Option<u64>,
    pub expires_at_unix_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AckStatus {
    Received,
    Duplicate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequestAck {
    pub protocol_version: u16,
    pub request_id: Uuid,
    pub status: AckStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequestError {
    InvalidRequest,
    UnsupportedVersion,
    RecipientMismatch,
    Busy,
    PolicyRejected,
    Expired,
    Timeout,
    Unreachable,
    ConnectionLost,
    CertificateMismatch,
    InvalidResponse,
    ClockSkew,
    IncompatibleMetadata,
    Cancelled,
    UnsupportedStorage,
    StorageUnavailable,
    IntegrityMismatch,
    SourceChanged,
    PinIncorrect,
    PinRateLimited,
    PinUnsupported,
    TransportUnavailable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ErrorResponse {
    pub error: RequestError,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum RequestState {
    #[default]
    Idle,
    SendingRequest(Uuid),
    WaitingForPin(Uuid),
    WaitingForRecipient(Uuid),
    Received(Uuid),
    Accepted(Uuid),
    Failed(Uuid, RequestError),
    Cancelled(Uuid),
    Expired(Uuid),
}

impl RequestState {
    pub fn blocks_submission(&self) -> bool {
        matches!(
            self,
            Self::SendingRequest(_)
                | Self::WaitingForPin(_)
                | Self::WaitingForRecipient(_)
                | Self::Accepted(_)
        )
    }
}

impl TransferRequest {
    pub fn from_draft(
        draft: &SendDraft,
        sender_id: Uuid,
        sender_name: String,
        sender_platform: String,
        now_ms: u64,
    ) -> Result<Self, RequestError> {
        if draft.items.is_empty()
            || draft.items.len() > MAX_ITEMS
            || draft.has_pending_metadata()
            || draft.has_metadata_errors()
        {
            return Err(RequestError::InvalidRequest);
        }
        let items = draft
            .items
            .iter()
            .map(RequestItem::from_selected)
            .collect::<Vec<_>>();
        let total_size = checked_total(&items)?;
        let value = Self {
            protocol_version: VERSION,
            request_id: Uuid::new_v4(),
            response_token: Uuid::new_v4(),
            sender_id,
            sender_name,
            sender_platform,
            recipient_id: draft
                .selected_device
                .ok_or(RequestError::RecipientMismatch)?,
            item_count: items.len(),
            items,
            total_size,
            expires_at_unix_ms: now_ms.saturating_add(TTL_SECS * 1000),
        };
        value.validate(value.recipient_id, now_ms)?;
        Ok(value)
    }

    pub fn validate(&self, recipient: Uuid, now_ms: u64) -> Result<(), RequestError> {
        self.validate_detailed(recipient, now_ms)
            .map_err(|(error, _)| error)
    }

    pub(crate) fn validate_detailed(
        &self,
        recipient: Uuid,
        now_ms: u64,
    ) -> Result<(), (RequestError, &'static str)> {
        use RequestError::*;
        if self.protocol_version != VERSION {
            return Err((UnsupportedVersion, "protocol"));
        }
        if self.recipient_id != recipient {
            return Err((RecipientMismatch, "recipient"));
        }
        if self.request_id.is_nil()
            || self.response_token.is_nil()
            || self.sender_id.is_nil()
            || recipient.is_nil()
            || self.sender_id == recipient
        {
            return Err((InvalidRequest, "identity"));
        }
        if !valid_label(&self.sender_name, 240)
            || self.sender_name.chars().count() > 64
            || !valid_label(&self.sender_platform, 32)
        {
            return Err((InvalidRequest, "sender_label"));
        }
        if self.expires_at_unix_ms <= now_ms {
            return Err((Expired, "expired"));
        }
        if self.expires_at_unix_ms > now_ms.saturating_add((TTL_SECS + 5) * 1000) {
            return Err((InvalidRequest, "clock_future"));
        }
        if self.items.is_empty()
            || self.items.len() > MAX_ITEMS
            || self.item_count != self.items.len()
        {
            return Err((InvalidRequest, "item_count"));
        }
        let mut ids = std::collections::HashSet::new();
        for item in &self.items {
            if item.id == 0
                || !ids.insert(item.id)
                || !safe_relative_path(&item.name)
                || !matches!(
                    item.kind.as_str(),
                    "file"
                        | "directory"
                        | "image"
                        | "video"
                        | "audio"
                        | "document"
                        | "archive"
                        | "text"
                        | "unknown"
                )
                || item
                    .mime_type
                    .as_ref()
                    .is_some_and(|mime| !valid_mime(mime))
            {
                return Err((InvalidRequest, "item_metadata"));
            }
        }
        if self.total_size != checked_total(&self.items).map_err(|e| (e, "total_overflow"))? {
            return Err((InvalidRequest, "total_size"));
        }
        Ok(())
    }
}

impl RequestItem {
    fn from_selected(item: &SelectedItem) -> Self {
        Self {
            id: item.id.0,
            name: item.display_name.clone(),
            kind: match item.kind {
                PayloadKind::Directory => "directory",
                PayloadKind::Image => "image",
                PayloadKind::Video => "video",
                PayloadKind::Audio => "audio",
                PayloadKind::Document => "document",
                PayloadKind::Archive => "archive",
                PayloadKind::Text => "text",
                PayloadKind::Unknown => "unknown",
                PayloadKind::File => "file",
            }
            .to_owned(),
            size_bytes: if item.metadata_state == MetadataState::Partial {
                None
            } else {
                item.size_bytes
            },
            mime_type: item.mime_type.clone(),
        }
    }
}

fn checked_total(items: &[RequestItem]) -> Result<Option<u64>, RequestError> {
    let mut total = 0_u64;
    let mut complete = true;
    for item in items {
        if let Some(size) = item.size_bytes {
            total = total
                .checked_add(size)
                .ok_or(RequestError::InvalidRequest)?;
        } else {
            complete = false;
        }
    }
    Ok(complete.then_some(total))
}

fn valid_label(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}

fn valid_mime(value: &str) -> bool {
    value.len() <= 127
        && value
            .split_once('/')
            .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$&^_+-./*".contains(&b))
}

pub fn safe_name(name: &str) -> bool {
    if !valid_label(name, 255)
        || matches!(name, "." | "..")
        || name.ends_with(['.', ' '])
        || name.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*'])
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !(stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && matches!(stem.as_bytes()[3], b'1'..=b'9'))
}

/// Wire names may include a relative directory path, never an absolute or traversing path.
pub fn safe_relative_path(name: &str) -> bool {
    name.len() <= 384
        && !name.starts_with('/')
        && !name.ends_with('/')
        && name.split('/').all(safe_name)
}
