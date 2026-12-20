use std::sync::Arc;

use rustls::{
    ClientConfig,
    pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer},
};

use super::{PinnedVerifier, QUIC_ALPN, server_config_for_quic};
use crate::services::discovery::identity::LocalIdentity;

pub(crate) fn quic_server_config(identity: &LocalIdentity) -> Result<quinn::ServerConfig, String> {
    let mut tls = server_config_for_quic(&identity.certificate_der, &identity.private_key_der)?;
    tls.alpn_protocols = vec![QUIC_ALPN.to_vec()];
    let crypto = quinn::crypto::rustls::QuicServerConfig::try_from(tls)
        .map_err(|error| format!("quic_server_tls:{error}"))?;
    let mut server = quinn::ServerConfig::with_crypto(Arc::new(crypto));
    let mut transport = quinn::TransportConfig::default();
    configure_transport(&mut transport);
    server.transport_config(Arc::new(transport));
    Ok(server)
}

pub(crate) fn quic_client_config(
    fingerprint: [u8; 32],
    identity: &LocalIdentity,
) -> std::io::Result<quinn::ClientConfig> {
    let certificate = CertificateDer::from(identity.certificate_der.clone());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(identity.private_key_der.clone()));
    let mut tls = ClientConfig::builder_with_protocol_versions(&[&rustls::version::TLS13])
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(PinnedVerifier::new(Some(fingerprint))))
        .with_client_auth_cert(vec![certificate], key)
        .map_err(std::io::Error::other)?;
    tls.alpn_protocols = vec![QUIC_ALPN.to_vec()];
    let crypto =
        quinn::crypto::rustls::QuicClientConfig::try_from(tls).map_err(std::io::Error::other)?;
    let mut client = quinn::ClientConfig::new(Arc::new(crypto));
    let mut transport = quinn::TransportConfig::default();
    configure_transport(&mut transport);
    client.transport_config(Arc::new(transport));
    Ok(client)
}

fn configure_transport(transport: &mut quinn::TransportConfig) {
    let max_streams: u32 = if cfg!(any(target_os = "android", target_os = "ios")) {
        8
    } else {
        16
    };
    transport.max_concurrent_bidi_streams(max_streams.into());
    transport.max_concurrent_uni_streams(0_u32.into());
    transport.max_idle_timeout(Some(quinn::VarInt::from_u32(30_000).into()));
    transport.stream_receive_window((8 * 1024 * 1024_u32).into());
    transport.receive_window((32 * 1024 * 1024_u32).into());
}
