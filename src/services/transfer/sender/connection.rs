use std::{
    io::{Read, Write},
    net::SocketAddr,
};

use crate::{
    domain::{
        Device,
        request::{ErrorResponse, RequestError, TransferRequest},
    },
    services::{
        discovery::quic::{self, TransportStream},
        discovery::tls,
        requests::{self, http},
        transport::{self, TransportCapabilities, TransportKind, TransportPreference},
    },
};

use super::super::protocol::{MAX_BATCH_BYTES, TRANSFER_VERSION, TransferCapabilities};

pub(in crate::services::transfer) struct PooledConnection {
    pub(in crate::services::transfer) peer_id: uuid::Uuid,
    pub(in crate::services::transfer) fingerprint: [u8; 32],
    pub(in crate::services::transfer) address: SocketAddr,
    pub(in crate::services::transfer) protocol_version: u16,
    pub(in crate::services::transfer) network_generation: u64,
    pub(in crate::services::transfer) capabilities: TransferCapabilities,
    pub(in crate::services::transfer) preference: TransportPreference,
    pub(in crate::services::transfer) transport: TransportKind,
    pub(in crate::services::transfer) quic_port: Option<u16>,
    pub(in crate::services::transfer) stream: TransportStream,
}

pub(in crate::services::transfer) fn ensure_connection(
    device: &Device,
    request: &TransferRequest,
    connection: &mut Option<PooledConnection>,
) -> Result<(), RequestError> {
    ensure_connection_with_preference(device, request, connection, None)
}

pub(in crate::services::transfer) fn ensure_connection_with_preference(
    device: &Device,
    request: &TransferRequest,
    connection: &mut Option<PooledConnection>,
    preference_override: Option<TransportPreference>,
) -> Result<(), RequestError> {
    let preference = preference_override
        .unwrap_or_else(|| crate::services::settings::load().transport_preference);
    let address: SocketAddr = device
        .address
        .parse()
        .map_err(|_| RequestError::Unreachable)?;
    let generation = crate::services::discovery::network_generation();
    if device.connection_candidates.iter().any(|candidate| {
        candidate.address == device.address
            && candidate.method == crate::domain::ConnectivityMethod::Internet
    }) {
        return ensure_internet_quic_connection(
            device, request, address, generation, preference, connection,
        );
    }
    let replace = connection.as_ref().is_none_or(|pooled| {
        pooled.peer_id != device.id
            || pooled.fingerprint != device.fingerprint
            || pooled.address != address
            || pooled.protocol_version != TRANSFER_VERSION
            || pooled.network_generation != generation
            || preference_override.is_some_and(|requested| pooled.preference != requested)
    });
    if !replace {
        return Ok(());
    }

    let mut stream = tls::transfer_stream(address, device.fingerprint, request.sender_id)
        .map_err(requests::client::io_error)?;
    let loopback_route = address.ip().is_loopback();
    let transfer_response = request_capabilities(&mut stream, "/v1/transfer/capabilities")?;
    let transfer_keep_alive = transfer_response.keep_alive;
    let capabilities = parse_transfer_capabilities(transfer_response)?;
    let can_query_transport = transfer_keep_alive && capabilities.supports("connection-reuse-v1");
    let (remote_capabilities, negotiation_keep_alive) = if can_query_transport {
        let expected_tcp_port = (!loopback_route).then_some(address.port());
        query_transport_capabilities(&mut stream, device.id, expected_tcp_port)?
    } else {
        (None, false)
    };
    let advertised_transports = remote_capabilities
        .as_ref()
        .map(|capabilities| capabilities.transports.as_slice())
        .unwrap_or(&[TransportKind::TcpTls]);
    // The emulator redirection used by the Windows dev route forwards TCP, not the
    // Android guest's advertised UDP port. Keep the authenticated loopback alias TCP-only.
    let remote_transports = if loopback_route {
        &[TransportKind::TcpTls][..]
    } else {
        advertised_transports
    };
    let selected = transport::select_transport(
        preference,
        &[TransportKind::TcpTls, TransportKind::Quic],
        remote_transports,
    )
    .map_err(|_| RequestError::TransportUnavailable)?;
    let (selected_stream, active_transport) = match selected {
        TransportKind::TcpTls => (
            TransportStream::Tcp(Box::new(stream)),
            TransportKind::TcpTls,
        ),
        TransportKind::Quic => {
            let quic_port = remote_capabilities
                .as_ref()
                .and_then(|capabilities| capabilities.quic_port)
                .ok_or(RequestError::InvalidResponse)?;
            drop(stream);
            match quic::connect_stream(
                device.id,
                address,
                quic_port,
                device.fingerprint,
                request.sender_id,
                generation,
            ) {
                Ok(stream) => (stream, TransportKind::Quic),
                Err(error)
                    if preference == TransportPreference::Automatic
                        && error.kind() != std::io::ErrorKind::PermissionDenied
                        && error.kind() != std::io::ErrorKind::InvalidData =>
                {
                    (
                        TransportStream::Tcp(Box::new(
                            tls::transfer_stream(address, device.fingerprint, request.sender_id)
                                .map_err(requests::client::io_error)?,
                        )),
                        TransportKind::TcpTls,
                    )
                }
                Err(error) => {
                    return Err(quic_connection_error(error));
                }
            }
        }
    };
    let selected_stream = if selected == TransportKind::TcpTls
        && (!negotiation_keep_alive
            || !transfer_keep_alive
            || !capabilities.supports("connection-reuse-v1"))
    {
        drop(selected_stream);
        TransportStream::Tcp(Box::new(
            tls::transfer_stream(address, device.fingerprint, request.sender_id)
                .map_err(requests::client::io_error)?,
        ))
    } else {
        selected_stream
    };
    *connection = Some(PooledConnection {
        peer_id: device.id,
        fingerprint: device.fingerprint,
        address,
        protocol_version: TRANSFER_VERSION,
        network_generation: generation,
        capabilities,
        preference,
        transport: active_transport,
        quic_port: remote_capabilities.and_then(|capabilities| capabilities.quic_port),
        stream: selected_stream,
    });
    Ok(())
}

fn ensure_internet_quic_connection(
    device: &Device,
    request: &TransferRequest,
    address: SocketAddr,
    generation: u64,
    preference: TransportPreference,
    connection: &mut Option<PooledConnection>,
) -> Result<(), RequestError> {
    if preference == TransportPreference::TcpTls {
        return Err(RequestError::TransportUnavailable);
    }
    if connection.as_ref().is_some_and(|pooled| {
        pooled.peer_id == device.id
            && pooled.fingerprint == device.fingerprint
            && pooled.address == address
            && pooled.protocol_version == TRANSFER_VERSION
            && pooled.network_generation == generation
            && pooled.transport == TransportKind::Quic
            && pooled.preference == preference
    }) {
        return Ok(());
    }
    let mut stream = quic::connect_stream_ice(
        device.id,
        request.request_id,
        device.fingerprint,
        request.sender_id,
        generation,
    )
    .map_err(requests::client::io_error)?;
    register_internet_transfer(&mut stream, request)?;
    let transfer_response = request_capabilities(&mut stream, "/v1/transfer/capabilities")?;
    let capabilities = parse_transfer_capabilities(transfer_response)?;
    let transport_response = request_capabilities(&mut stream, "/v1/transport/capabilities")?;
    if !transport_response.start.starts_with("HTTP/1.1 200 ") {
        return Err(
            serde_json::from_slice::<ErrorResponse>(&transport_response.body)
                .map(|response| response.error)
                .unwrap_or(RequestError::InvalidResponse),
        );
    }
    let remote: transport::TransportCapabilities = serde_json::from_slice(&transport_response.body)
        .map_err(|_| RequestError::InvalidResponse)?;
    remote
        .validate_for_route(device.id, None)
        .map_err(|_| RequestError::InvalidResponse)?;
    if !remote.transports.contains(&TransportKind::Quic) {
        return Err(RequestError::TransportUnavailable);
    }
    *connection = Some(PooledConnection {
        peer_id: device.id,
        fingerprint: device.fingerprint,
        address,
        protocol_version: TRANSFER_VERSION,
        network_generation: generation,
        capabilities,
        preference,
        transport: TransportKind::Quic,
        // Use the public STUN mapping, which may differ from the peer's bound UDP port.
        quic_port: Some(address.port()),
        stream,
    });
    Ok(())
}

pub(in crate::services::transfer) fn open_parallel_stream(
    device: &Device,
    request_id: uuid::Uuid,
    sender_id: uuid::Uuid,
    transport: TransportKind,
    preference: TransportPreference,
    quic_port: Option<u16>,
    network_generation: u64,
) -> Result<TransportStream, RequestError> {
    let address: SocketAddr = device
        .address
        .parse()
        .map_err(|_| RequestError::Unreachable)?;
    if transport == TransportKind::Quic {
        let internet = device.connection_candidates.iter().any(|candidate| {
            candidate.address == device.address
                && candidate.method == crate::domain::ConnectivityMethod::Internet
        });
        let stream = if internet {
            quic::connect_stream_ice(
                device.id,
                request_id,
                device.fingerprint,
                sender_id,
                network_generation,
            )
        } else {
            quic::connect_stream(
                device.id,
                address,
                quic_port.ok_or(RequestError::InvalidResponse)?,
                device.fingerprint,
                sender_id,
                network_generation,
            )
        };
        match stream {
            Ok(stream) => return Ok(stream),
            Err(error)
                if preference == TransportPreference::Automatic
                    && error.kind() != std::io::ErrorKind::PermissionDenied
                    && error.kind() != std::io::ErrorKind::InvalidData => {}
            Err(error) => {
                return Err(quic_connection_error(error));
            }
        }
    }
    tls::transfer_stream(address, device.fingerprint, sender_id)
        .map(Box::new)
        .map(TransportStream::Tcp)
        .map_err(requests::client::io_error)
}

fn quic_connection_error(error: std::io::Error) -> RequestError {
    match error.kind() {
        std::io::ErrorKind::PermissionDenied => RequestError::CertificateMismatch,
        std::io::ErrorKind::InvalidData => RequestError::InvalidResponse,
        std::io::ErrorKind::TimedOut => RequestError::Timeout,
        std::io::ErrorKind::ConnectionRefused
        | std::io::ErrorKind::ConnectionReset
        | std::io::ErrorKind::NotConnected
        | std::io::ErrorKind::AddrNotAvailable => RequestError::Unreachable,
        _ => RequestError::TransportUnavailable,
    }
}

fn register_internet_transfer<S: Read + Write>(
    stream: &mut S,
    transfer: &TransferRequest,
) -> Result<(), RequestError> {
    use crate::domain::request::{AckStatus, RequestAck, VERSION};

    let body = serde_json::to_vec(transfer).map_err(|_| RequestError::InvalidRequest)?;
    if body.len() > crate::domain::request::MAX_BODY {
        return Err(RequestError::InvalidRequest);
    }
    let header = format!(
        "POST /v1/transfer-requests HTTP/1.1\r\nHost: dosend.local\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n",
        body.len()
    );
    stream
        .write_all(header.as_bytes())
        .and_then(|_| stream.write_all(&body))
        .and_then(|_| stream.flush())
        .map_err(requests::client::io_error)?;
    let response = http::read(stream, 4096)?;
    if !response.start.starts_with("HTTP/1.1 200 ") {
        return Err(serde_json::from_slice::<ErrorResponse>(&response.body)
            .map(|response| response.error)
            .unwrap_or(RequestError::InvalidResponse));
    }
    let ack: RequestAck =
        serde_json::from_slice(&response.body).map_err(|_| RequestError::InvalidResponse)?;
    if ack.protocol_version != VERSION
        || ack.request_id != transfer.request_id
        || !matches!(ack.status, AckStatus::Received | AckStatus::Duplicate)
    {
        return Err(RequestError::InvalidResponse);
    }
    Ok(())
}

fn request_capabilities<S: Read + Write>(
    stream: &mut S,
    route: &str,
) -> Result<http::Message, RequestError> {
    let request =
        format!("GET {route} HTTP/1.1\r\nHost: dosend.local\r\nConnection: keep-alive\r\n\r\n");
    stream
        .write_all(request.as_bytes())
        .and_then(|_| stream.flush())
        .map_err(requests::client::io_error)?;
    http::read(stream, 4096)
}

fn parse_transfer_capabilities(
    response: http::Message,
) -> Result<TransferCapabilities, RequestError> {
    let capabilities = if response.start.starts_with("HTTP/1.1 200 ") {
        let caps: TransferCapabilities =
            serde_json::from_slice(&response.body).map_err(|_| RequestError::InvalidResponse)?;
        if caps.protocol_version != TRANSFER_VERSION
            || caps.capabilities.len() > 32
            || caps
                .capabilities
                .iter()
                .any(|value| value.is_empty() || value.len() > 64)
            || caps.max_batch_files > super::super::batch::MAX_BATCH_FILES
            || caps.max_batch_bytes > MAX_BATCH_BYTES
        {
            return Err(RequestError::InvalidResponse);
        }
        caps
    } else if response.start.starts_with("HTTP/1.1 404 ") {
        TransferCapabilities::default()
    } else {
        return Err(serde_json::from_slice::<ErrorResponse>(&response.body)
            .map(|response| response.error)
            .unwrap_or(RequestError::InvalidResponse));
    };
    Ok(capabilities)
}

fn query_transport_capabilities<S: Read + Write>(
    stream: &mut S,
    expected_device_id: uuid::Uuid,
    expected_tcp_port: Option<u16>,
) -> Result<(Option<TransportCapabilities>, bool), RequestError> {
    let response = request_capabilities(stream, "/v1/transport/capabilities")?;
    if response.start.starts_with("HTTP/1.1 404 ") {
        return Ok((None, response.keep_alive));
    }
    if !response.start.starts_with("HTTP/1.1 200 ") {
        return Err(serde_json::from_slice::<ErrorResponse>(&response.body)
            .map(|response| response.error)
            .unwrap_or(RequestError::InvalidResponse));
    }
    let capabilities: TransportCapabilities =
        serde_json::from_slice(&response.body).map_err(|_| RequestError::InvalidResponse)?;
    capabilities
        .validate_for_route(expected_device_id, expected_tcp_port)
        .map_err(|_| RequestError::InvalidResponse)?;
    Ok((Some(capabilities), response.keep_alive))
}
