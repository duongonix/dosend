use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::request::Decision;
use crate::domain::request::VERSION as REQUEST_VERSION;

pub const TRANSFER_VERSION: u16 = 1;
pub const HASH_BYTES: u64 = 32;
pub const MAX_FILE_BYTES: u64 = 1_u64 << 40;
pub const MAX_BATCH_FILES: usize = 128;
pub const MAX_BATCH_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransferCapabilities {
    pub protocol_version: u16,
    pub capabilities: Vec<String>,
    pub max_batch_files: usize,
    pub max_batch_bytes: u64,
}

impl TransferCapabilities {
    pub fn supports(&self, capability: &str) -> bool {
        self.protocol_version == TRANSFER_VERSION
            && self.capabilities.iter().any(|value| value == capability)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchUploadAck {
    pub protocol_version: u16,
    pub request_id: Uuid,
    pub files: Vec<UploadAck>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UploadAck {
    pub protocol_version: u16,
    pub request_id: Uuid,
    pub file_id: u64,
    pub received_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransferFailure {
    pub protocol_version: u16,
    pub request_id: Uuid,
    pub response_token: Uuid,
    #[serde(default, skip_serializing_if = "is_false")]
    pub discard_session: bool,
}

fn is_false(value: &bool) -> bool {
    !value
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionStatusQuery {
    pub protocol_version: u16,
    pub request_id: Uuid,
    pub response_token: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionStatusAck {
    pub protocol_version: u16,
    pub request_id: Uuid,
    pub decision: Decision,
    pub completed_files: Vec<UploadAck>,
    pub active_files: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SegmentStatusQuery {
    pub protocol_version: u16,
    pub request_id: Uuid,
    pub response_token: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SegmentFileStatus {
    pub file_id: u64,
    pub file_size: u64,
    pub segment_size: u64,
    pub file_hash: [u8; 32],
    pub completed_segments: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SegmentStatusAck {
    pub protocol_version: u16,
    pub request_id: Uuid,
    pub files: Vec<SegmentFileStatus>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SegmentUploadAck {
    pub protocol_version: u16,
    pub request_id: Uuid,
    pub file_id: u64,
    pub segment_index: u32,
    pub received_bytes: u64,
    pub file_completed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FailureAck {
    pub protocol_version: u16,
    pub request_id: Uuid,
}

impl UploadAck {
    pub fn valid_for(&self, request_id: Uuid, file_id: u64, size: u64) -> bool {
        self.protocol_version == TRANSFER_VERSION
            && self.request_id == request_id
            && self.file_id == file_id
            && self.received_bytes == size
    }
}

pub fn compatible_request_version(version: u16) -> bool {
    version == REQUEST_VERSION
}
