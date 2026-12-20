use super::http;
use crate::{
    domain::{Device, request::*},
    services::{
        discovery::{quic, tls},
        transport::TransportPreference,
    },
};
use serde::de::DeserializeOwned;
use std::{io::Write, net::SocketAddr, time::Duration};

#[cfg(test)]
mod tests;

pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
const MAX_CONTROL_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SendError {
    Request(RequestError),
    PinRequired(Box<crate::services::security::PinChallenge>),
}

impl SendError {
    pub fn request_error(&self) -> RequestError {
        match self {
            Self::Request(error) => *error,
            Self::PinRequired(_) => RequestError::PinUnsupported,
        }
    }
}

pub fn send(device: &Device, request: &TransferRequest) -> Result<RequestAck, RequestError> {
    send_with_pin(device, request, None).map_err(|error| error.request_error())
}

pub fn send_with_pin(
    device: &Device,
    request: &TransferRequest,
    pin: Option<(&crate::services::security::PinChallenge, &str)>,
) -> Result<RequestAck, SendError> {
    if device.id != request.recipient_id {
        return Err(SendError::Request(RequestError::RecipientMismatch));
    }
    request
        .validate(device.id, super::now_ms())
        .map_err(SendError::Request)?;
    {
        if tls::local_identity_id()
            .map_err(io_error)
            .map_err(SendError::Request)?
            != request.sender_id
        {
            return Err(SendError::Request(RequestError::RecipientMismatch));
        }
    }
    let body = serde_json::to_vec(request)
        .map_err(|_| SendError::Request(RequestError::InvalidRequest))?;
    let (challenge_header, proof_header) = if let Some((challenge, pin)) = pin {
        if challenge.request_id != request.request_id
            || challenge.sender_id != request.sender_id
            || challenge.recipient_id != request.recipient_id
        {
            return Err(SendError::Request(RequestError::InvalidRequest));
        }
        let proof = crate::services::security::pin_proof(pin, challenge).map_err(|error| {
            SendError::Request(match error {
                crate::services::security::PinChallengeError::Expired => RequestError::Expired,
                _ => RequestError::InvalidRequest,
            })
        })?;
        (Some(challenge.challenge_id.to_string()), Some(proof))
    } else {
        (None, None)
    };
    let response = post_wire(
        device,
        "/v1/transfer-requests",
        &body,
        challenge_header.as_deref(),
        proof_header.as_deref(),
        Some(request.request_id),
    )
    .map_err(SendError::Request)?;
    if response.start.starts_with("HTTP/1.1 428 ") {
        let challenge: PinRequiredWire = serde_json::from_slice(&response.body)
            .map_err(|_| SendError::Request(RequestError::InvalidResponse))?;
        if challenge.error != "pin_required"
            || challenge.challenge.request_id != request.request_id
            || challenge.challenge.sender_id != request.sender_id
            || challenge.challenge.recipient_id != request.recipient_id
        {
            return Err(SendError::Request(RequestError::InvalidResponse));
        }
        return Err(SendError::PinRequired(Box::new(challenge.challenge)));
    }
    let ack: RequestAck = decode_response(response).map_err(SendError::Request)?;
    if ack.protocol_version != VERSION || ack.request_id != request.request_id {
        log::warn!("Send request failed: ACK protocol or request ID mismatch");
        return Err(SendError::Request(RequestError::InvalidResponse));
    }
    Ok(ack)
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PinRequiredWire {
    error: String,
    challenge: crate::services::security::PinChallenge,
}

pub fn decision(
    device: &Device,
    request: &TransferRequest,
    cancel: bool,
) -> Result<Decision, RequestError> {
    if device.id != request.recipient_id {
        return Err(RequestError::RecipientMismatch);
    }
    let query = DecisionQuery::from(request);
    let body = serde_json::to_vec(&query).map_err(|_| RequestError::InvalidRequest)?;
    let route = if cancel {
        "/v1/transfer-requests/cancel"
    } else {
        "/v1/transfer-requests/status"
    };
    let response: DecisionResponse = post(device, route, &body)?;
    if response.protocol_version != VERSION || response.request_id != request.request_id {
        return Err(RequestError::InvalidResponse);
    }
    Ok(response.decision)
}

/// Exact route and pin are shared by discovery introduction and the metadata control channel.
pub(crate) fn post<T: DeserializeOwned>(
    device: &Device,
    route: &str,
    body: &[u8],
) -> Result<T, RequestError> {
    decode_response(post_wire(device, route, body, None, None, None)?)
}

fn post_wire(
    device: &Device,
    route: &str,
    body: &[u8],
    pin_challenge: Option<&str>,
    pin_proof: Option<&str>,
    request_id: Option<uuid::Uuid>,
) -> Result<http::Message, RequestError> {
    if !device.available || device.fingerprint == [0; 32] {
        return Err(RequestError::RecipientMismatch);
    }
    if body.len() > MAX_BODY {
        return Err(RequestError::InvalidRequest);
    }
    let sender_id = tls::local_identity_id().map_err(io_error)?;
    let mut last_error = RequestError::Unreachable;
    for candidate in crate::services::connectivity::ranked_candidates(device) {
        let address = match candidate.address.parse::<SocketAddr>() {
            Ok(address) => address,
            Err(_) => continue,
        };
        let result = if candidate.method == crate::domain::ConnectivityMethod::Internet {
            if crate::services::settings::load().transport_preference == TransportPreference::TcpTls
            {
                return Err(RequestError::TransportUnavailable);
            }
            post_wire_over_quic(
                address,
                device,
                sender_id,
                route,
                body,
                pin_challenge,
                pin_proof,
                request_id,
            )
        } else {
            post_wire_to_address(address, device, route, body, pin_challenge, pin_proof)
        };
        match result {
            Ok(response) => return Ok(response),
            Err(error @ (RequestError::Timeout | RequestError::Unreachable)) => {
                last_error = error;
            }
            Err(error) => return Err(error),
        }
    }
    Err(last_error)
}

fn post_wire_over_quic(
    address: SocketAddr,
    device: &Device,
    sender_id: uuid::Uuid,
    route: &str,
    body: &[u8],
    pin_challenge: Option<&str>,
    pin_proof: Option<&str>,
    request_id: Option<uuid::Uuid>,
) -> Result<http::Message, RequestError> {
    let generation = crate::services::discovery::network_generation();
    let mut stream = match request_id {
        Some(request_id) => quic::connect_stream_ice(
            device.id,
            request_id,
            device.fingerprint,
            sender_id,
            generation,
        ),
        None => quic::connect_stream(
            device.id,
            address,
            address.port(),
            device.fingerprint,
            sender_id,
            generation,
        ),
    }
    .map_err(io_error)?;
    let pin_fields = match (pin_challenge, pin_proof) {
        (Some(challenge), Some(proof)) => {
            format!("X-Dosend-Pin-Challenge: {challenge}\r\nX-Dosend-Pin-Proof: {proof}\r\n")
        }
        (None, None) => String::new(),
        _ => return Err(RequestError::InvalidRequest),
    };
    let header = format!(
        "POST {route} HTTP/1.1\r\nHost: dosend.local\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{pin_fields}Connection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(header.as_bytes())
        .and_then(|_| stream.write_all(body))
        .and_then(|_| stream.flush())
        .map_err(io_error)?;
    let head = http::read_head(&mut stream, MAX_CONTROL_RESPONSE_BYTES as u64)
        .map_err(|error| response_read_error(route, "quic_http_head", error))?;
    let response = http::read_body(&mut stream, head, MAX_CONTROL_RESPONSE_BYTES)
        .map_err(|error| response_read_error(route, "quic_http_body", error))?;
    if response.content_type.as_deref() != Some("application/json") {
        log::warn!("QUIC control response failed: route={route} stage=content_type");
        return Err(RequestError::InvalidResponse);
    }
    Ok(response)
}

fn post_wire_to_address(
    address: SocketAddr,
    device: &Device,
    route: &str,
    body: &[u8],
    pin_challenge: Option<&str>,
    pin_proof: Option<&str>,
) -> Result<http::Message, RequestError> {
    let mut stream = tls::authenticated_request_stream(
        address,
        device.fingerprint,
        CONNECT_TIMEOUT,
        REQUEST_TIMEOUT,
    )
    .map_err(io_error)?;
    let pin_fields = match (pin_challenge, pin_proof) {
        (Some(challenge), Some(proof)) => {
            format!("X-Dosend-Pin-Challenge: {challenge}\r\nX-Dosend-Pin-Proof: {proof}\r\n")
        }
        (None, None) => String::new(),
        _ => return Err(RequestError::InvalidRequest),
    };
    let header = format!(
        "POST {route} HTTP/1.1\r\nHost: dosend.local\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{pin_fields}Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes()).map_err(io_error)?;
    stream.write_all(body).map_err(io_error)?;
    stream.flush().map_err(io_error)?;
    let head = http::read_head(&mut stream, MAX_CONTROL_RESPONSE_BYTES as u64)
        .map_err(|error| response_read_error(route, "http_head", error))?;
    let response = http::read_body(&mut stream, head, MAX_CONTROL_RESPONSE_BYTES)
        .map_err(|error| response_read_error(route, "http_body", error))?;
    if response.content_type.as_deref() != Some("application/json") {
        log::warn!("Control response failed: route={route} stage=content_type");
        return Err(RequestError::InvalidResponse);
    }
    Ok(response)
}

fn decode_response<T: DeserializeOwned>(response: http::Message) -> Result<T, RequestError> {
    if !response.start.starts_with("HTTP/1.1 200 ") {
        return match serde_json::from_slice::<ErrorResponse>(&response.body) {
            Ok(error) => {
                log::warn!(
                    "Control request rejected: error={:?} reason={}",
                    error.error,
                    response
                        .rejection_reason
                        .as_deref()
                        .unwrap_or("unspecified")
                );
                Err(match (error.error, response.rejection_reason.as_deref()) {
                    (RequestError::InvalidRequest, Some("clock_future")) => RequestError::ClockSkew,
                    (RequestError::InvalidRequest, Some("metadata_json")) => {
                        RequestError::IncompatibleMetadata
                    }
                    _ => error.error,
                })
            }
            Err(error) => {
                log::warn!(
                    "Control error response malformed: json={:?} line={} column={}",
                    error.classify(),
                    error.line(),
                    error.column()
                );
                Err(RequestError::InvalidResponse)
            }
        };
    }
    serde_json::from_slice(&response.body).map_err(|error| {
        log::warn!(
            "Control success response malformed: json={:?} line={} column={}",
            error.classify(),
            error.line(),
            error.column()
        );
        RequestError::InvalidResponse
    })
}

fn response_read_error(route: &str, stage: &str, error: RequestError) -> RequestError {
    log::warn!("Control response failed: route={route} stage={stage} error={error:?}");
    match error {
        RequestError::InvalidRequest => RequestError::InvalidResponse,
        other => other,
    }
}

pub fn io_error(error: std::io::Error) -> RequestError {
    if error
        .to_string()
        .contains("certificate fingerprint mismatch")
    {
        return RequestError::CertificateMismatch;
    }
    match error.kind() {
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => RequestError::Timeout,
        _ => RequestError::Unreachable,
    }
}
