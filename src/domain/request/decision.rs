//! Receiver decisions are read only by the request's unguessable per-attempt token.
use super::{RequestError, TransferRequest, VERSION};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Pending,
    Accepted,
    Rejected,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionQuery {
    pub protocol_version: u16,
    pub request_id: Uuid,
    pub response_token: Uuid,
}

impl From<&TransferRequest> for DecisionQuery {
    fn from(request: &TransferRequest) -> Self {
        Self {
            protocol_version: VERSION,
            request_id: request.request_id,
            response_token: request.response_token,
        }
    }
}

impl DecisionQuery {
    pub fn validate(&self) -> Result<(), RequestError> {
        if self.protocol_version != VERSION {
            return Err(RequestError::UnsupportedVersion);
        }
        if self.request_id.is_nil() || self.response_token.is_nil() {
            return Err(RequestError::InvalidRequest);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionResponse {
    pub protocol_version: u16,
    pub request_id: Uuid,
    pub decision: Decision,
}
