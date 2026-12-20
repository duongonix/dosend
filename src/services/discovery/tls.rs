use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    sync::{Arc, Mutex, OnceLock, RwLock},
    time::Duration,
};

use rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, Error, SignatureScheme, StreamOwned,
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime},
    server::danger::{ClientCertVerified, ClientCertVerifier},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::domain::{ConnectionCandidate, ConnectivityMethod, Device, DeviceStatus, TrustState};

pub(crate) use super::identity::LocalIdentity;
use super::mdns::Advertisement;

const MAX_RESPONSE_BYTES: usize = 8 * 1024;
const MAX_HEADER_BYTES: usize = 2 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(4);
pub(crate) const QUIC_ALPN: &[u8] = b"dosend-quic/1";
static LOCAL_IDENTITY_CACHE: OnceLock<RwLock<Option<LocalIdentity>>> = OnceLock::new();

#[path = "tls/quic.rs"]
mod quic_config;
pub(crate) use quic_config::{quic_client_config, quic_server_config};
#[path = "tls/metadata.rs"]
mod metadata;
use metadata::{kind_name, normalize_platform, parse_kind};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct DeviceInfo {
    pub device_id: Uuid,
    pub device_name: String,
    pub platform: String,
    pub device_type: String,
    pub protocol_major: u16,
    pub protocol_minor: u16,
    pub capabilities: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tcp_port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quic_port: Option<u16>,
}

pub(crate) fn server_config(identity: &LocalIdentity) -> Result<Arc<rustls::ServerConfig>, String> {
    server_config_for(&identity.certificate_der, &identity.private_key_der).map(Arc::new)
}

#[cfg(not(test))]
pub(crate) fn valid_key_pair(certificate_der: &[u8], private_key_der: &[u8]) -> bool {
    server_config_for(certificate_der, private_key_der).is_ok()
}

fn server_config_for(
    certificate_der: &[u8],
    private_key_der: &[u8],
) -> Result<rustls::ServerConfig, String> {
    server_config_with_client_auth(certificate_der, private_key_der, false)
}

fn server_config_for_quic(
    certificate_der: &[u8],
    private_key_der: &[u8],
) -> Result<rustls::ServerConfig, String> {
    server_config_with_client_auth(certificate_der, private_key_der, true)
}

fn server_config_with_client_auth(
    certificate_der: &[u8],
    private_key_der: &[u8],
    require_client_certificate: bool,
) -> Result<rustls::ServerConfig, String> {
    let certificate = CertificateDer::from(certificate_der.to_vec());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(private_key_der.to_vec()));
    rustls::ServerConfig::builder_with_protocol_versions(&[&rustls::version::TLS13])
        .with_client_cert_verifier(Arc::new(PresentedClientCertVerifier {
            require_client_certificate,
            ..Default::default()
        }))
        .with_single_cert(vec![certificate], key)
        .map_err(|error| format!("tls_server_config:{error}"))
}

pub(crate) fn device_info(identity: &LocalIdentity) -> DeviceInfo {
    DeviceInfo {
        device_id: identity.id,
        device_name: identity.name.clone(),
        platform: identity.platform.to_ascii_lowercase(),
        device_type: kind_name(identity.kind).to_owned(),
        protocol_major: 1,
        protocol_minor: 0,
        capabilities: vec![
            "discovery".to_owned(),
            "transfer-request-v2".to_owned(),
            "peer-introduction-v1".to_owned(),
            "mutual-tls-v1".to_owned(),
            "pin-challenge-v1".to_owned(),
            "tcp-tls-v1".to_owned(),
            "transport-negotiation-v1".to_owned(),
        ],
        tcp_port: None,
        quic_port: None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ProbeError {
    Timeout,
    Unreachable,
    InvalidResponse,
    Incompatible,
    IdentityMismatch,
    FingerprintMismatch,
}

pub(crate) fn probe(
    address: SocketAddr,
    expected_fingerprint: Option<[u8; 32]>,
    advertised: Option<&Advertisement>,
) -> Result<Device, ProbeError> {
    let started = std::time::Instant::now();
    let stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).map_err(map_io_error)?;
    stream
        .set_read_timeout(Some(CONNECT_TIMEOUT))
        .map_err(|_| ProbeError::Unreachable)?;
    stream
        .set_write_timeout(Some(CONNECT_TIMEOUT))
        .map_err(|_| ProbeError::Unreachable)?;

    let verifier = Arc::new(PinnedVerifier::new(expected_fingerprint));
    let config = ClientConfig::builder_with_protocol_versions(&[&rustls::version::TLS13])
        .dangerous()
        .with_custom_certificate_verifier(verifier.clone())
        .with_no_client_auth();
    let server_name = ServerName::IpAddress(address.ip().into());
    let connection = rustls::ClientConnection::new(Arc::new(config), server_name)
        .map_err(|_| ProbeError::Unreachable)?;
    let mut stream = StreamOwned::new(connection, stream);
    stream
        .write_all(
            b"GET /v1/device/info HTTP/1.1\r\nHost: dosend.local\r\nAccept: application/json\r\nConnection: close\r\n\r\n",
        )
        .map_err(map_io_error)?;
    stream.flush().map_err(map_io_error)?;
    let body = read_http_body(&mut stream, started)?;
    let info: DeviceInfo =
        serde_json::from_slice(&body).map_err(|_| ProbeError::InvalidResponse)?;
    if info.protocol_major != 1 {
        return Err(ProbeError::Incompatible);
    }
    if advertised.is_some_and(|candidate| {
        candidate.id != info.device_id
            || candidate.fingerprint != verifier.fingerprint().unwrap_or_default()
    }) {
        return Err(ProbeError::IdentityMismatch);
    }
    if !super::identity::valid_device_name(&info.device_name) {
        return Err(ProbeError::InvalidResponse);
    }
    let fingerprint = verifier.fingerprint().ok_or(ProbeError::InvalidResponse)?;
    let address_text = match address {
        SocketAddr::V6(value) if value.scope_id() > 0 => {
            format!("[{}%{}]:{}", value.ip(), value.scope_id(), value.port())
        }
        SocketAddr::V6(value) => format!("[{}]:{}", value.ip(), value.port()),
        SocketAddr::V4(value) => format!("{}:{}", value.ip(), value.port()),
    };
    Ok(Device {
        id: info.device_id,
        name: info.device_name,
        platform: normalize_platform(&info.platform),
        address: address_text.clone(),
        kind: match parse_kind(&info.device_type) {
            crate::domain::DeviceKind::Unknown => {
                crate::domain::DeviceKind::from_platform(&info.platform)
            }
            kind => kind,
        },
        available: true,
        status: DeviceStatus::Online,
        trust: TrustState::Unpaired,
        fingerprint,
        connection_candidates: vec![ConnectionCandidate {
            address: address_text,
            method: ConnectivityMethod::LocalNetwork,
            verified_latency_ms: started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
        }],
    })
}

#[cfg(test)]
pub(crate) fn request_stream(
    address: SocketAddr,
    pin: [u8; 32],
    connect_timeout: Duration,
    total_timeout: Duration,
) -> std::io::Result<StreamOwned<rustls::ClientConnection, super::deadline::DeadlineSocket>> {
    let deadline = std::time::Instant::now() + total_timeout;
    let stream = TcpStream::connect_timeout(&address, connect_timeout)?;
    let config = ClientConfig::builder_with_protocol_versions(&[&rustls::version::TLS13])
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(PinnedVerifier::new(Some(pin))))
        .with_no_client_auth();
    let name = ServerName::IpAddress(address.ip().into());
    let connection =
        rustls::ClientConnection::new(Arc::new(config), name).map_err(std::io::Error::other)?;
    Ok(StreamOwned::new(
        connection,
        super::deadline::DeadlineSocket::new(stream, deadline),
    ))
}

pub(crate) fn authenticated_request_stream(
    address: SocketAddr,
    pin: [u8; 32],
    connect_timeout: Duration,
    total_timeout: Duration,
) -> std::io::Result<StreamOwned<rustls::ClientConnection, super::deadline::DeadlineSocket>> {
    let identity = local_identity()?;
    let deadline = std::time::Instant::now() + total_timeout;
    let stream = TcpStream::connect_timeout(&address, connect_timeout)?;
    let config = authenticated_client_config(pin, &identity)?;
    let name = ServerName::IpAddress(address.ip().into());
    let connection = rustls::ClientConnection::new(config, name).map_err(std::io::Error::other)?;
    Ok(StreamOwned::new(
        connection,
        super::deadline::DeadlineSocket::new(stream, deadline),
    ))
}

pub(crate) type TransferStream =
    StreamOwned<rustls::ClientConnection, super::deadline::DeadlineSocket>;

pub(crate) fn transfer_stream(
    address: SocketAddr,
    pin: [u8; 32],
    sender_id: Uuid,
) -> std::io::Result<StreamOwned<rustls::ClientConnection, super::deadline::DeadlineSocket>> {
    let stream = TcpStream::connect_timeout(&address, Duration::from_secs(3))?;
    let identity = local_identity()?;
    if identity.id != sender_id {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "local sender identity mismatch",
        ));
    }
    let mut stream = StreamOwned::new(
        rustls::ClientConnection::new(
            authenticated_client_config(pin, &identity)?,
            ServerName::IpAddress(address.ip().into()),
        )
        .map_err(std::io::Error::other)?,
        super::deadline::DeadlineSocket::new(
            stream,
            std::time::Instant::now() + Duration::from_secs(8),
        ),
    );
    stream.conn.complete_io(&mut stream.sock)?;
    stream.sock.set_idle_timeout(Duration::from_secs(30));
    Ok(stream)
}

fn authenticated_client_config(
    pin: [u8; 32],
    identity: &LocalIdentity,
) -> std::io::Result<Arc<ClientConfig>> {
    let certificate = CertificateDer::from(identity.certificate_der.clone());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(identity.private_key_der.clone()));
    ClientConfig::builder_with_protocol_versions(&[&rustls::version::TLS13])
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(PinnedVerifier::new(Some(pin))))
        .with_client_auth_cert(vec![certificate], key)
        .map(Arc::new)
        .map_err(std::io::Error::other)
}

pub(crate) fn local_identity() -> std::io::Result<LocalIdentity> {
    let cache = LOCAL_IDENTITY_CACHE.get_or_init(|| RwLock::new(None));
    if let Some(identity) = cache.read().ok().and_then(|identity| identity.clone()) {
        return Ok(identity);
    }
    let identity = LocalIdentity::load_or_create(&super::identity::default_device_name())
        .map_err(std::io::Error::other)?;
    if let Ok(mut cached) = cache.write() {
        *cached = Some(identity.clone());
    }
    Ok(identity)
}

pub(crate) fn cache_local_identity(identity: LocalIdentity) {
    let cache = LOCAL_IDENTITY_CACHE.get_or_init(|| RwLock::new(None));
    if let Ok(mut cached) = cache.write() {
        *cached = Some(identity);
    }
}

pub(crate) fn local_identity_id() -> std::io::Result<Uuid> {
    local_identity().map(|identity| identity.id)
}

pub(crate) fn fingerprint(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn read_http_body(
    stream: &mut impl Read,
    started: std::time::Instant,
) -> Result<Vec<u8>, ProbeError> {
    let mut response = Vec::with_capacity(1024);
    let mut header_end = None;
    let mut expected_body_len = None;
    let mut chunk = [0_u8; 1024];

    loop {
        if started.elapsed() > TOTAL_TIMEOUT {
            return Err(ProbeError::Timeout);
        }
        let read = stream.read(&mut chunk).map_err(map_io_error)?;
        if read == 0 {
            break;
        }
        if response.len().saturating_add(read) > MAX_RESPONSE_BYTES + MAX_HEADER_BYTES {
            return Err(ProbeError::InvalidResponse);
        }
        response.extend_from_slice(&chunk[..read]);

        if header_end.is_none() {
            header_end = find_header_end(&response);
            if let Some(end) = header_end {
                if end > MAX_HEADER_BYTES {
                    return Err(ProbeError::InvalidResponse);
                }
                let headers = std::str::from_utf8(&response[..end])
                    .map_err(|_| ProbeError::InvalidResponse)?;
                expected_body_len = parse_content_length(headers)?;
                if expected_body_len.is_none_or(|length| length > MAX_RESPONSE_BYTES) {
                    return Err(ProbeError::InvalidResponse);
                }
                if !headers.lines().next().is_some_and(|line| {
                    line.starts_with("HTTP/1.1 200 ") || line.starts_with("HTTP/1.0 200 ")
                }) {
                    return Err(ProbeError::InvalidResponse);
                }
            }
        }
        if let (Some(end), Some(body_len)) = (header_end, expected_body_len)
            && response.len() >= end + 4 + body_len
        {
            return Ok(response[end + 4..end + 4 + body_len].to_vec());
        }
    }

    let end = header_end.ok_or(ProbeError::InvalidResponse)?;
    let body_len = expected_body_len.ok_or(ProbeError::InvalidResponse)?;
    if response.len() != end + 4 + body_len {
        return Err(ProbeError::InvalidResponse);
    }
    Ok(response[end + 4..].to_vec())
}

fn parse_content_length(headers: &str) -> Result<Option<usize>, ProbeError> {
    if headers
        .lines()
        .skip(1)
        .any(|line| line.to_ascii_lowercase().starts_with("transfer-encoding:"))
    {
        return Err(ProbeError::InvalidResponse);
    }
    let mut value = None;
    for line in headers.lines().skip(1) {
        let Some((name, content)) = line.split_once(':') else {
            continue;
        };
        if name.eq_ignore_ascii_case("content-length") {
            if value.is_some() {
                return Err(ProbeError::InvalidResponse);
            }
            value = Some(
                content
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| ProbeError::InvalidResponse)?,
            );
        }
        if name.eq_ignore_ascii_case("location") {
            return Err(ProbeError::InvalidResponse);
        }
    }
    value.ok_or(ProbeError::InvalidResponse).map(Some)
}

fn find_header_end(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|window| window == b"\r\n\r\n")
}

fn map_io_error(error: std::io::Error) -> ProbeError {
    if error
        .to_string()
        .contains("certificate fingerprint mismatch")
    {
        return ProbeError::FingerprintMismatch;
    }
    match error.kind() {
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => ProbeError::Timeout,
        _ => ProbeError::Unreachable,
    }
}

#[derive(Debug)]
struct PinnedVerifier {
    expected: Option<[u8; 32]>,
    seen: Mutex<Option<[u8; 32]>>,
}

impl PinnedVerifier {
    fn new(expected: Option<[u8; 32]>) -> Self {
        Self {
            expected,
            seen: Mutex::new(None),
        }
    }

    fn fingerprint(&self) -> Option<[u8; 32]> {
        Some(*self.seen.lock().ok()?.as_ref()?)
    }
}

impl ServerCertVerifier for PinnedVerifier {
    fn verify_server_cert(
        &self,
        certificate: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        if certificate.as_ref().is_empty() {
            return Err(Error::InvalidCertificate(CertificateError::BadEncoding));
        }
        let observed = fingerprint(certificate.as_ref());
        if self.expected.is_some_and(|expected| expected != observed) {
            return Err(Error::General(
                "certificate fingerprint mismatch".to_owned(),
            ));
        }
        *self
            .seen
            .lock()
            .map_err(|_| Error::General("certificate verifier unavailable".to_owned()))? =
            Some(observed);
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            certificate,
            signature,
            signature_algorithms(),
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            certificate,
            signature,
            signature_algorithms(),
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        signature_algorithms().supported_schemes()
    }
}

fn signature_algorithms() -> &'static rustls::crypto::WebPkiSupportedAlgorithms {
    static ALGORITHMS: OnceLock<rustls::crypto::WebPkiSupportedAlgorithms> = OnceLock::new();
    ALGORITHMS
        .get_or_init(|| rustls::crypto::ring::default_provider().signature_verification_algorithms)
}

#[derive(Debug, Default)]
struct PresentedClientCertVerifier {
    root_hints: Vec<rustls::DistinguishedName>,
    require_client_certificate: bool,
}

impl ClientCertVerifier for PresentedClientCertVerifier {
    fn client_auth_mandatory(&self) -> bool {
        self.require_client_certificate
    }

    fn root_hint_subjects(&self) -> &[rustls::DistinguishedName] {
        &self.root_hints
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        if end_entity.as_ref().is_empty() || !intermediates.is_empty() {
            return Err(Error::InvalidCertificate(CertificateError::BadEncoding));
        }
        // Trust is established by the TLS CertificateVerify proof and the fingerprint
        // bound to the request; Dosend identities are self-signed and have no CA chain.
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            certificate,
            signature,
            signature_algorithms(),
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            certificate,
            signature,
            signature_algorithms(),
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        signature_algorithms().supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_RESPONSE_BYTES, find_header_end, parse_content_length};

    #[test]
    fn rejects_duplicate_or_unbounded_http_lengths_and_redirects() {
        assert_eq!(
            parse_content_length("HTTP/1.1 200 OK\r\nContent-Length: 8\r\n"),
            Ok(Some(8))
        );
        assert!(
            parse_content_length("HTTP/1.1 200 OK\r\nContent-Length: 8\r\nContent-Length: 8\r\n")
                .is_err()
        );
        assert!(parse_content_length("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n").is_err());
        const { assert!(MAX_RESPONSE_BYTES < 16_384) };
        assert_eq!(find_header_end(b"HTTP/1.1 200 OK\r\n\r\n{}"), Some(15));
    }
}
