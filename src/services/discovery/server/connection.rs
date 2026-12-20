use std::{
    io::{Read, Write},
    net::{IpAddr, TcpStream},
    sync::{Arc, Mutex},
    time::Duration,
};

use rustls::StreamOwned;

use super::connection_helpers::{
    TransferSubmissionError, error_response, invalid_metadata_response, pin_required_response,
    receive_transfer_request,
};
use super::{Channels, tls};
use crate::{
    domain::request::*,
    services::{
        requests::http,
        transfer::{
            protocol::{
                FailureAck, HASH_BYTES, MAX_BATCH_BYTES, MAX_BATCH_FILES, MAX_FILE_BYTES,
                SegmentStatusAck, SegmentStatusQuery, SessionStatusQuery, TRANSFER_VERSION,
                TransferCapabilities, TransferFailure,
            },
            receiver, segment_receiver,
        },
    },
};
pub(crate) fn serve_connection(
    stream: TcpStream,
    config: Arc<rustls::ServerConfig>,
    info: Arc<Mutex<tls::DeviceInfo>>,
    inbox: impl Into<Channels>,
) -> Result<(), String> {
    let channels = inbox.into();
    let tcp_port = stream.local_addr().map_err(|_| "local_address")?.port();
    // Accepted sockets may inherit a nonblocking listener's mode on Windows.
    // rustls's synchronous I/O must wait within the explicit request deadline.
    stream.set_nonblocking(false).map_err(|_| "socket_mode")?;
    let ip = stream.peer_addr().map_err(|_| "peer_address")?.ip();
    let stream = super::super::deadline::DeadlineSocket::new(
        stream,
        std::time::Instant::now() + Duration::from_secs(8),
    );
    let connection = rustls::ServerConnection::new(config).map_err(|error| error.to_string())?;
    let mut stream = StreamOwned::new(connection, stream);
    stream
        .conn
        .complete_io(&mut stream.sock)
        .map_err(|error| error.to_string())?;
    let peer_fingerprint = stream
        .conn
        .peer_certificates()
        .and_then(|certificates| certificates.first())
        .map(|certificate| tls::fingerprint(certificate.as_ref()));
    serve_authenticated(stream, ip, tcp_port, peer_fingerprint, info, channels)
}

pub(crate) trait RequestIo: Read + Write {
    fn set_idle_timeout(&mut self, timeout: Duration);
}

impl RequestIo for StreamOwned<rustls::ServerConnection, super::super::deadline::DeadlineSocket> {
    fn set_idle_timeout(&mut self, timeout: Duration) {
        self.sock.set_idle_timeout(timeout);
    }
}

pub(crate) fn serve_authenticated<S: RequestIo>(
    mut stream: S,
    ip: IpAddr,
    tcp_port: u16,
    peer_fingerprint: Option<[u8; 32]>,
    info: Arc<Mutex<tls::DeviceInfo>>,
    channels: Channels,
) -> Result<(), String> {
    loop {
        stream.set_idle_timeout(Duration::from_secs(30));
        let head = http::read_head(&mut stream, MAX_FILE_BYTES.saturating_add(HASH_BYTES))
            .map_err(|error| format!("http_header:{error:?}"))?;
        let request_keep_alive = head.keep_alive;
        let mut reusable = false;
        let pin_challenge = head.pin_challenge.clone();
        let pin_proof = head.pin_proof.clone();
        let mut response = if receiver::is_upload(&head.start) {
            let recipient = info
                .lock()
                .map_err(|_| "device_info_unavailable")?
                .device_id;
            let fingerprint = peer_fingerprint.unwrap_or([0; 32]);
            if receiver::is_segment_upload(&head.start) {
                stream.set_idle_timeout(Duration::from_secs(30));
                match segment_receiver::receive(
                    &mut stream,
                    head,
                    &channels.requests,
                    &channels.segments,
                    recipient,
                    fingerprint,
                    channels.receive_root.as_deref(),
                ) {
                    Ok(ack) => {
                        reusable = request_keep_alive;
                        http::response(
                            "201 Created",
                            &serde_json::to_vec(&ack).map_err(|error| error.to_string())?,
                        )
                    }
                    Err(error) => error_response(error),
                }
            } else if receiver::is_batch_upload(&head.start) {
                stream.set_idle_timeout(Duration::from_secs(30));
                match receiver::receive_batch_authorized(
                    &mut stream,
                    head,
                    &channels.requests,
                    recipient,
                    fingerprint,
                    channels.receive_root.as_deref(),
                ) {
                    Ok(ack) => {
                        reusable = request_keep_alive;
                        http::response(
                            "201 Created",
                            &serde_json::to_vec(&ack).map_err(|error| error.to_string())?,
                        )
                    }
                    Err(error) => error_response(error),
                }
            } else {
                match receiver::authorize_upload(head, &channels.requests, recipient, fingerprint) {
                    Ok(upload) => {
                        stream.set_idle_timeout(Duration::from_secs(30));
                        match receiver::receive_authorized(
                            &mut stream,
                            upload,
                            &channels.requests,
                            recipient,
                            channels.receive_root.as_deref(),
                        ) {
                            Ok(ack) => {
                                reusable = request_keep_alive;
                                http::response(
                                    "201 Created",
                                    &serde_json::to_vec(&ack).map_err(|error| error.to_string())?,
                                )
                            }
                            Err(error) => error_response(error),
                        }
                    }
                    Err(error) => error_response(error),
                }
            }
        } else {
            match http::read_body(&mut stream, head, MAX_BODY) {
                Ok(request) => {
                    reusable = request_keep_alive;
                    match request {
                        request if request.start == "GET /v1/device/info HTTP/1.1" => {
                            let info = info.lock().map_err(|_| "device_info_unavailable")?;
                            let body =
                                serde_json::to_vec(&*info).map_err(|error| error.to_string())?;
                            http::response("200 OK", &body)
                        }
                        request if request.start == "GET /v1/transfer/capabilities HTTP/1.1" => {
                            let capabilities = TransferCapabilities {
                                protocol_version: TRANSFER_VERSION,
                                capabilities: vec![
                                    "connection-reuse-v1".to_owned(),
                                    "batch-transfer-v1".to_owned(),
                                    "segmented-transfer-v1".to_owned(),
                                ],
                                max_batch_files: MAX_BATCH_FILES,
                                max_batch_bytes: MAX_BATCH_BYTES,
                            };
                            let body = serde_json::to_vec(&capabilities)
                                .map_err(|error| error.to_string())?;
                            http::response("200 OK", &body)
                        }
                        request if request.start == "GET /v1/transport/capabilities HTTP/1.1" => {
                            let device = info.lock().map_err(|_| "device_info_unavailable")?;
                            crate::services::transport::capability_response(
                                device.device_id,
                                device.tcp_port.unwrap_or(tcp_port),
                                device.quic_port,
                            )?
                        }
                        request if request.start == "POST /v1/discovery/introduce HTTP/1.1" => {
                            let local = info
                                .lock()
                                .map_err(|_| "device_info_unavailable")?
                                .device_id;
                            let candidate = if request.content_type.as_deref()
                                == Some("application/json")
                                && request.body.len() <= 2048
                            {
                                serde_json::from_slice::<super::super::introductions::Introduction>(
                                    &request.body,
                                )
                                .ok()
                                .and_then(|intro| intro.candidate(local))
                            } else {
                                None
                            };
                            match (candidate, channels.introductions.as_ref()) {
                                (Some(candidate), Some(events)) => {
                                    if events.try_send(candidate).is_ok() {
                                        http::response(
                                            "200 OK",
                                            &serde_json::to_vec(
                                                &super::super::introductions::IntroductionAck {
                                                    device_id: local,
                                                },
                                            )
                                            .map_err(|_| "intro_encode")?,
                                        )
                                    } else {
                                        error_response(RequestError::Busy)
                                    }
                                }
                                _ => error_response(RequestError::InvalidRequest),
                            }
                        }
                        request if request.start == "POST /v1/transfer-requests HTTP/1.1" => {
                            let result = if request.content_type.as_deref()
                                != Some("application/json")
                            {
                                Err(TransferSubmissionError::InvalidMetadata("content_type"))
                            } else {
                                let recipient = info
                                    .lock()
                                    .map_err(|_| "device_info_unavailable")?
                                    .device_id;
                                match serde_json::from_slice::<TransferRequest>(&request.body) {
                                    Err(error) => {
                                        log::warn!(
                                            "Incoming metadata JSON rejected: category={:?} line={} column={}",
                                            error.classify(),
                                            error.line(),
                                            error.column()
                                        );
                                        Err(TransferSubmissionError::InvalidMetadata(
                                            "metadata_json",
                                        ))
                                    }
                                    Ok(transfer) => receive_transfer_request(
                                        transfer,
                                        recipient,
                                        ip,
                                        peer_fingerprint,
                                        pin_challenge.as_deref(),
                                        pin_proof.as_deref(),
                                        &channels.requests,
                                    ),
                                }
                            };
                            match result {
                                Ok(ack) => http::response(
                                    "200 OK",
                                    &serde_json::to_vec(&ack).map_err(|_| "ack_encode")?,
                                ),
                                Err(TransferSubmissionError::PinRequired(challenge)) => {
                                    pin_required_response(*challenge)
                                }
                                Err(TransferSubmissionError::Request(error)) => {
                                    error_response(error)
                                }
                                Err(TransferSubmissionError::InvalidMetadata(reason)) => {
                                    invalid_metadata_response(reason)
                                }
                            }
                        }
                        request
                            if matches!(
                                request.start.as_str(),
                                "POST /v1/transfer-requests/status HTTP/1.1"
                                    | "POST /v1/transfer-requests/cancel HTTP/1.1"
                            ) =>
                        {
                            let recipient = info
                                .lock()
                                .map_err(|_| "device_info_unavailable")?
                                .device_id;
                            let result = if request.content_type.as_deref()
                                != Some("application/json")
                                || request.body.len() > 1024
                            {
                                Err(RequestError::InvalidRequest)
                            } else {
                                serde_json::from_slice::<DecisionQuery>(&request.body)
                                    .map_err(|_| RequestError::InvalidRequest)
                                    .and_then(|query| {
                                        channels.requests.status_authenticated(
                                            &query,
                                            recipient,
                                            request.start.contains("/cancel "),
                                            peer_fingerprint.unwrap_or([0; 32]),
                                        )
                                    })
                            };
                            match result {
                                Ok(status) => http::response(
                                    "200 OK",
                                    &serde_json::to_vec(&status).map_err(|_| "decision_encode")?,
                                ),
                                Err(error) => error_response(error),
                            }
                        }
                        request if request.start == "POST /v1/transfer/session/status HTTP/1.1" => {
                            let recipient = info
                                .lock()
                                .map_err(|_| "device_info_unavailable")?
                                .device_id;
                            let result = if request.content_type.as_deref()
                                != Some("application/json")
                                || request.body.len() > 1024
                            {
                                Err(RequestError::InvalidRequest)
                            } else {
                                serde_json::from_slice::<SessionStatusQuery>(&request.body)
                                    .map_err(|_| RequestError::InvalidRequest)
                                    .and_then(|query| {
                                        channels.requests.transfer_status_authenticated(
                                            &query,
                                            recipient,
                                            peer_fingerprint.unwrap_or([0; 32]),
                                        )
                                    })
                            };
                            match result {
                                Ok(status) => http::response(
                                    "200 OK",
                                    &serde_json::to_vec(&status).map_err(|_| "status_encode")?,
                                ),
                                Err(error) => error_response(error),
                            }
                        }
                        request
                            if request.start
                                == "POST /v1/transfer/session/segments/status HTTP/1.1" =>
                        {
                            let recipient = info
                                .lock()
                                .map_err(|_| "device_info_unavailable")?
                                .device_id;
                            let result = if request.content_type.as_deref()
                                != Some("application/json")
                                || request.body.len() > 1024
                            {
                                Err(RequestError::InvalidRequest)
                            } else {
                                serde_json::from_slice::<SegmentStatusQuery>(&request.body)
                                    .map_err(|_| RequestError::InvalidRequest)
                                    .and_then(|query| {
                                        if query.protocol_version != TRANSFER_VERSION {
                                            return Err(RequestError::UnsupportedVersion);
                                        }
                                        let transfer = channels.requests.session_request_authenticated(
                                            query.request_id,
                                            query.response_token,
                                            recipient,
                                            peer_fingerprint.unwrap_or([0; 32]),
                                        )?;
                                        let destination = channels.requests.session_receive_destination(
                                            query.request_id,
                                            query.response_token,
                                            recipient,
                                        )?;
                                        let root = crate::services::transfer::storage::receive_root_for_destination(
                                            &destination,
                                            channels.receive_root.as_deref(),
                                        ).map_err(|_| RequestError::StorageUnavailable)?;
                                        channels.segments.restore_for_request(&transfer, &destination, root)?;
                                        Ok(SegmentStatusAck {
                                            protocol_version: TRANSFER_VERSION,
                                            request_id: query.request_id,
                                            files: channels.segments.status(query.request_id)?,
                                        })
                                    })
                            };
                            match result {
                                Ok(status) => http::response(
                                    "200 OK",
                                    &serde_json::to_vec(&status)
                                        .map_err(|_| "segment_status_encode")?,
                                ),
                                Err(error) => error_response(error),
                            }
                        }
                        request if request.start == "POST /v1/transfer/failure HTTP/1.1" => {
                            let recipient = info
                                .lock()
                                .map_err(|_| "device_info_unavailable")?
                                .device_id;
                            let result = if request.content_type.as_deref()
                                != Some("application/json")
                                || request.body.len() > 1024
                            {
                                Err(RequestError::InvalidRequest)
                            } else {
                                serde_json::from_slice::<TransferFailure>(&request.body)
                                    .map_err(|_| RequestError::InvalidRequest)
                                    .and_then(|failure| {
                                        if failure.protocol_version != TRANSFER_VERSION {
                                            return Err(RequestError::UnsupportedVersion);
                                        }
                                        if failure.discard_session {
                                            channels.requests.cancel_transfer_authenticated(
                                                failure.request_id,
                                                failure.response_token,
                                                recipient,
                                                peer_fingerprint.unwrap_or([0; 32]),
                                            )?;
                                            channels.segments.remove_session(failure.request_id);
                                        } else {
                                            channels.requests.fail_transfer_authenticated(
                                                failure.request_id,
                                                failure.response_token,
                                                recipient,
                                                peer_fingerprint.unwrap_or([0; 32]),
                                            )?;
                                        }
                                        Ok(FailureAck {
                                            protocol_version: TRANSFER_VERSION,
                                            request_id: failure.request_id,
                                        })
                                    })
                            };
                            match result {
                                Ok(ack) => http::response(
                                    "200 OK",
                                    &serde_json::to_vec(&ack).map_err(|_| "failure_ack")?,
                                ),
                                Err(error) => error_response(error),
                            }
                        }
                        _ => http::response("404 Not Found", b"{}"),
                    }
                }
                Err(RequestError::InvalidRequest) => invalid_metadata_response("http_body"),
                Err(error) => error_response(error),
            }
        };
        if reusable {
            http::enable_keep_alive(&mut response);
        }
        stream
            .write_all(&response)
            .map_err(|error| error.to_string())?;
        stream.flush().map_err(|error| error.to_string())?;
        if !reusable {
            break;
        }
    }
    Ok(())
}
