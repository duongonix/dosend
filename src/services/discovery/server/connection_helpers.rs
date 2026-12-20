use std::net::IpAddr;

use uuid::Uuid;

use crate::{
    domain::request::{ErrorResponse, RequestAck, RequestError, TransferRequest},
    services::requests::{Inbox, http},
};

pub(super) fn error_response(error: RequestError) -> Vec<u8> {
    response_with_reason(
        error,
        (error == RequestError::InvalidRequest).then_some("receiver_error"),
    )
}

fn response_with_reason(error: RequestError, reason: Option<&'static str>) -> Vec<u8> {
    let status = match error {
        RequestError::Busy => "429 Too Many Requests",
        RequestError::PolicyRejected | RequestError::RecipientMismatch => "403 Forbidden",
        RequestError::UnsupportedVersion => "426 Upgrade Required",
        RequestError::PinUnsupported => "426 Upgrade Required",
        RequestError::PinIncorrect => "403 Forbidden",
        RequestError::PinRateLimited => "429 Too Many Requests",
        RequestError::Expired => "410 Gone",
        RequestError::StorageUnavailable => "507 Insufficient Storage",
        RequestError::UnsupportedStorage
        | RequestError::IntegrityMismatch
        | RequestError::SourceChanged => "422 Unprocessable Content",
        _ => "400 Bad Request",
    };
    let body = serde_json::to_vec(&ErrorResponse { error }).unwrap_or_default();
    let mut response = http::response(status, &body);
    if let Some(reason) = reason {
        let position = response.windows(4).position(|bytes| bytes == b"\r\n\r\n");
        if let Some(position) = position {
            response.splice(
                position + 2..position + 2,
                format!("X-Dosend-Rejection: {reason}\r\n").bytes(),
            );
        }
    }
    response
}

pub(super) enum TransferSubmissionError {
    Request(RequestError),
    InvalidMetadata(&'static str),
    PinRequired(Box<crate::services::security::PinChallenge>),
}

pub(super) fn invalid_metadata_response(reason: &'static str) -> Vec<u8> {
    response_with_reason(RequestError::InvalidRequest, Some(reason))
}

pub(super) fn receive_transfer_request(
    request: TransferRequest,
    recipient: Uuid,
    ip: IpAddr,
    fingerprint: Option<[u8; 32]>,
    challenge_id: Option<&str>,
    proof: Option<&str>,
    inbox: &Inbox,
) -> Result<RequestAck, TransferSubmissionError> {
    request
        .validate_detailed(recipient, crate::services::requests::now_ms())
        .map_err(|(error, reason)| {
            log::warn!("Incoming request rejected: error={error:?} reason={reason}");
            if error == RequestError::InvalidRequest {
                TransferSubmissionError::InvalidMetadata(reason)
            } else {
                TransferSubmissionError::Request(error)
            }
        })?;
    let settings = crate::services::settings::load();
    let fingerprint = fingerprint.unwrap_or([0; 32]);
    let mut pin_verified = false;
    if settings.receive.require_pin {
        if fingerprint == [0; 32] {
            return Err(TransferSubmissionError::Request(
                RequestError::PinUnsupported,
            ));
        }
        match (challenge_id, proof) {
            (Some(challenge), Some(proof)) => {
                let challenge = Uuid::parse_str(challenge)
                    .map_err(|_| TransferSubmissionError::InvalidMetadata("pin_challenge"))?;
                crate::services::security::verify_pin_challenge(
                    challenge,
                    request.request_id,
                    request.sender_id,
                    recipient,
                    fingerprint,
                    proof,
                )
                .map_err(|error| {
                    TransferSubmissionError::Request(match error {
                        crate::services::security::PinChallengeError::Invalid => {
                            RequestError::PinIncorrect
                        }
                        crate::services::security::PinChallengeError::Expired => {
                            RequestError::Expired
                        }
                        crate::services::security::PinChallengeError::RateLimited => {
                            RequestError::PinRateLimited
                        }
                        _ => RequestError::StorageUnavailable,
                    })
                })?;
                pin_verified = true;
            }
            (None, None) => {
                let challenge = crate::services::security::begin_pin_challenge(
                    request.request_id,
                    request.sender_id,
                    recipient,
                    fingerprint,
                )
                .map_err(|error| {
                    TransferSubmissionError::Request(match error {
                        crate::services::security::PinChallengeError::RateLimited => {
                            RequestError::PinRateLimited
                        }
                        crate::services::security::PinChallengeError::Invalid => {
                            RequestError::InvalidRequest
                        }
                        _ => RequestError::StorageUnavailable,
                    })
                })?;
                return Err(TransferSubmissionError::PinRequired(Box::new(challenge)));
            }
            _ => {
                return Err(TransferSubmissionError::InvalidMetadata("pin_headers"));
            }
        }
    } else if challenge_id.is_some() || proof.is_some() {
        return Err(TransferSubmissionError::InvalidMetadata("unexpected_pin"));
    }
    inbox
        .receive_authenticated_with_pin(request, recipient, ip, fingerprint, pin_verified)
        .map_err(|error| {
            if error == RequestError::InvalidRequest {
                TransferSubmissionError::InvalidMetadata("inbox_validation")
            } else {
                TransferSubmissionError::Request(error)
            }
        })
}

pub(super) fn pin_required_response(challenge: crate::services::security::PinChallenge) -> Vec<u8> {
    #[derive(serde::Serialize)]
    struct Response {
        error: &'static str,
        challenge: crate::services::security::PinChallenge,
    }
    let body = serde_json::to_vec(&Response {
        error: "pin_required",
        challenge,
    })
    .unwrap_or_default();
    http::response("428 Precondition Required", &body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_requests_always_include_exactly_one_diagnostic_header() {
        for (wire, expected) in [
            (
                error_response(RequestError::InvalidRequest),
                "receiver_error",
            ),
            (invalid_metadata_response("content_type"), "content_type"),
            (invalid_metadata_response("http_body"), "http_body"),
        ] {
            let response = http::read(&mut wire.as_slice(), 1024).unwrap();
            assert_eq!(response.rejection_reason.as_deref(), Some(expected));
            let legacy: ErrorResponse = serde_json::from_slice(&response.body).unwrap();
            assert_eq!(legacy.error, RequestError::InvalidRequest);
        }
    }
}
