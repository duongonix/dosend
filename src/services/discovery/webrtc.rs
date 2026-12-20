use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};

use rustls::pki_types::CertificateDer;
use tokio::sync::{mpsc, watch};
use webrtc::{
    data_channel::{DataChannel, DataChannelEvent, RTCDataChannelInit},
    peer_connection::{
        PeerConnection, PeerConnectionBuilder, PeerConnectionEventHandler, RTCCertificate,
        RTCConfigurationBuilder, RTCIceGatheringState, RTCIceServer, RTCSessionDescription,
        SettingEngineBuilder,
        crypto::{self, RTCCryptoProvider, SignatureScheme},
    },
    runtime::TokioRuntime,
};

const CHANNEL_LABEL: &str = "dosend-transfer-v1";
const CHANNEL_PROTOCOL: &str = "dosend-web-v1";
const MAX_DESCRIPTION_BYTES: usize = 20_000;
const GATHER_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Clone)]
struct Events {
    gathering_complete: watch::Sender<bool>,
    remote_channel: mpsc::Sender<Arc<dyn DataChannel>>,
}

#[async_trait::async_trait]
impl PeerConnectionEventHandler for Events {
    async fn on_ice_gathering_state_change(&self, state: RTCIceGatheringState) {
        if state == RTCIceGatheringState::Complete {
            self.gathering_complete.send_replace(true);
        }
    }

    async fn on_data_channel(&self, channel: Arc<dyn DataChannel>) {
        let matches = matches!(
            (channel.label().await, channel.protocol().await),
            (Ok(label), Ok(protocol)) if label == CHANNEL_LABEL && protocol == CHANNEL_PROTOCOL
        );
        if matches {
            let _ = self.remote_channel.send(channel).await;
        } else {
            let _ = channel.close().await;
        }
    }
}

/// Native WebRTC negotiation using the same registered certificate and DataChannel labels as Dosend Web.
pub struct NativeWebRtcAdapter {
    peer: Arc<dyn PeerConnection>,
    remote_channels: mpsc::Receiver<Arc<dyn DataChannel>>,
    local_channel: Option<Arc<dyn DataChannel>>,
    gathering_complete: watch::Receiver<bool>,
    expected_peer_fingerprint: Option<String>,
}

impl NativeWebRtcAdapter {
    pub async fn new(
        identity: &crate::services::discovery::identity::LocalIdentity,
        ice_servers: Vec<RTCIceServer>,
    ) -> Result<Self, String> {
        let provider: Arc<dyn RTCCryptoProvider> = Arc::new(crypto::providers::RingProvider::new());
        let certificate = RTCCertificate::from_pkcs8(
            provider.crypto(),
            SignatureScheme::EcdsaP256Sha256,
            vec![CertificateDer::from(identity.certificate_der.clone())],
            &identity.private_key_der,
            SystemTime::now() + Duration::from_secs(10 * 365 * 24 * 60 * 60),
        )
        .map_err(|_| "webrtc_identity_certificate_invalid".to_owned())?;
        let local_fingerprint = identity
            .fingerprint
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let fingerprints = certificate
            .get_fingerprints(provider.crypto())
            .map_err(|_| "webrtc_identity_certificate_invalid".to_owned())?;
        if fingerprints.len() != 1
            || fingerprints[0].value.replace(':', "").to_lowercase() != local_fingerprint
        {
            return Err("webrtc_identity_fingerprint_mismatch".to_owned());
        }

        let config = RTCConfigurationBuilder::default()
            .with_ice_servers(ice_servers)
            .with_certificates(vec![certificate])
            .build();
        let setting_engine = SettingEngineBuilder::default()
            .with_crypto_provider(provider)
            .build();
        let (gathering_complete, gather_rx) = watch::channel(false);
        let (channel_tx, channel_rx) = mpsc::channel(1);
        let handler = Events {
            gathering_complete,
            remote_channel: channel_tx,
        };
        let peer = PeerConnectionBuilder::new()
            .with_configuration(config)
            .with_setting_engine(setting_engine)
            .with_runtime(Arc::new(TokioRuntime))
            .with_handler(Arc::new(handler))
            .with_udp_addrs(vec!["0.0.0.0:0"])
            .with_data_channel_send_buffer_limit(1024 * 1024)
            .build()
            .await
            .map_err(|_| "webrtc_peer_init_failed".to_owned())?;

        Ok(Self {
            peer: Arc::new(peer),
            remote_channels: channel_rx,
            local_channel: None,
            gathering_complete: gather_rx,
            expected_peer_fingerprint: None,
        })
    }

    pub async fn create_offer(&mut self) -> Result<String, String> {
        let init = RTCDataChannelInit {
            ordered: true,
            protocol: CHANNEL_PROTOCOL.to_owned(),
            ..Default::default()
        };
        self.local_channel = Some(
            self.peer
                .create_data_channel(CHANNEL_LABEL, Some(init))
                .await
                .map_err(|_| "webrtc_channel_create_failed".to_owned())?,
        );
        let offer = self
            .peer
            .create_offer(None)
            .await
            .map_err(|_| "webrtc_offer_create_failed".to_owned())?;
        self.peer
            .set_local_description(offer)
            .await
            .map_err(|_| "webrtc_offer_set_failed".to_owned())?;
        self.wait_for_gathering().await?;
        let local = self
            .peer
            .local_description()
            .await
            .ok_or_else(|| "webrtc_offer_missing".to_owned())?;
        validate_description(&local.sdp, "offer", &fingerprint(&local.sdp)?)?;
        Ok(local.sdp)
    }

    pub async fn accept_offer(
        &mut self,
        offer_sdp: &str,
        expected_peer_fingerprint: &str,
    ) -> Result<String, String> {
        validate_description(offer_sdp, "offer", expected_peer_fingerprint)?;
        self.expected_peer_fingerprint = Some(normalize_fingerprint(expected_peer_fingerprint)?);
        let offer = RTCSessionDescription::offer(offer_sdp.to_owned())
            .map_err(|_| "webrtc_offer_invalid".to_owned())?;
        self.peer
            .set_remote_description(offer)
            .await
            .map_err(|_| "webrtc_offer_set_failed".to_owned())?;
        let answer = self
            .peer
            .create_answer(None)
            .await
            .map_err(|_| "webrtc_answer_create_failed".to_owned())?;
        self.peer
            .set_local_description(answer)
            .await
            .map_err(|_| "webrtc_answer_set_failed".to_owned())?;
        self.wait_for_gathering().await?;
        let local = self
            .peer
            .local_description()
            .await
            .ok_or_else(|| "webrtc_answer_missing".to_owned())?;
        validate_description(&local.sdp, "answer", &fingerprint(&local.sdp)?)?;
        Ok(local.sdp)
    }

    pub async fn apply_answer(
        &self,
        answer_sdp: &str,
        expected_peer_fingerprint: &str,
    ) -> Result<(), String> {
        validate_description(answer_sdp, "answer", expected_peer_fingerprint)?;
        let answer = RTCSessionDescription::answer(answer_sdp.to_owned())
            .map_err(|_| "webrtc_answer_invalid".to_owned())?;
        self.peer
            .set_remote_description(answer)
            .await
            .map_err(|_| "webrtc_answer_set_failed".to_owned())
    }

    pub async fn wait_for_data_channel(&mut self) -> Result<Arc<dyn DataChannel>, String> {
        if let Some(channel) = self.local_channel.take() {
            return Ok(channel);
        }
        tokio::time::timeout(GATHER_TIMEOUT, self.remote_channels.recv())
            .await
            .map_err(|_| "webrtc_channel_timeout".to_owned())?
            .ok_or_else(|| "webrtc_channel_closed".to_owned())
    }

    pub async fn poll_channel(channel: &dyn DataChannel) -> Result<DataChannelEvent, String> {
        channel
            .poll()
            .await
            .ok_or_else(|| "webrtc_channel_closed".to_owned())
    }

    pub async fn close(&self) {
        let _ = self.peer.close().await;
    }

    async fn wait_for_gathering(&mut self) -> Result<(), String> {
        if *self.gathering_complete.borrow() {
            return Ok(());
        }
        tokio::time::timeout(GATHER_TIMEOUT, async {
            while self.gathering_complete.changed().await.is_ok() {
                if *self.gathering_complete.borrow_and_update() {
                    return;
                }
            }
        })
        .await
        .map_err(|_| "webrtc_ice_gathering_timeout".to_owned())
    }
}

fn validate_description(sdp: &str, expected_type: &str, fingerprint: &str) -> Result<(), String> {
    if sdp.len() > MAX_DESCRIPTION_BYTES
        || !sdp.starts_with("v=0\r\n")
        || sdp
            .chars()
            .any(|character| character.is_control() && character != '\r' && character != '\n')
        || !sdp.lines().any(|line| {
            let fields = line.split_ascii_whitespace().collect::<Vec<_>>();
            fields.len() >= 4
                && fields[0] == "m=application"
                && fields[2] == "UDP/DTLS/SCTP"
                && fields[3] == "webrtc-datachannel"
        })
        || !matches!(expected_type, "offer" | "answer")
    {
        return Err("webrtc_description_invalid".to_owned());
    }
    let expected = normalize_fingerprint(fingerprint)?;
    let fingerprints = sdp
        .lines()
        .filter_map(|line| line.strip_prefix("a=fingerprint:sha-256 "))
        .map(normalize_fingerprint)
        .collect::<Result<Vec<_>, _>>()?;
    if fingerprints.is_empty()
        || fingerprints.len() > 8
        || fingerprints.iter().any(|actual| actual != &expected)
    {
        return Err("webrtc_peer_fingerprint_mismatch".to_owned());
    }
    let valid_setup = sdp.lines().any(|line| match expected_type {
        "offer" => line == "a=setup:actpass",
        "answer" => matches!(line, "a=setup:active" | "a=setup:passive"),
        _ => false,
    });
    if !valid_setup {
        return Err("webrtc_description_role_invalid".to_owned());
    }
    Ok(())
}

fn fingerprint(sdp: &str) -> Result<String, String> {
    sdp.lines()
        .find_map(|line| line.strip_prefix("a=fingerprint:sha-256 "))
        .map(str::to_owned)
        .ok_or_else(|| "webrtc_fingerprint_missing".to_owned())
}

fn normalize_fingerprint(value: &str) -> Result<String, String> {
    let normalized = value.replace(':', "").to_ascii_lowercase();
    if normalized.len() != 64 || !normalized.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("webrtc_fingerprint_invalid".to_owned());
    }
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::discovery::identity::LocalIdentity;

    #[test]
    fn sdp_validation_binds_fingerprint_and_requires_a_data_channel() {
        let fingerprint = "ab".repeat(32);
        let formatted_fingerprint = fingerprint
            .as_bytes()
            .chunks(2)
            .map(|chunk| format!("{}{}", char::from(chunk[0]), char::from(chunk[1])))
            .collect::<Vec<_>>()
            .join(":");
        let sdp = format!(
            "v=0\r\no=- 1 1 IN IP4 127.0.0.1\r\ns=-\r\nt=0 0\r\nm=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\na=setup:actpass\r\na=fingerprint:sha-256 {formatted_fingerprint}\r\n"
        );
        assert!(validate_description(&sdp, "offer", &fingerprint).is_ok());
        assert!(validate_description(&sdp, "offer", &"cd".repeat(32)).is_err());
        assert!(
            validate_description(
                &sdp.replace("m=application", "m=audio"),
                "offer",
                &fingerprint
            )
            .is_err()
        );
        assert!(validate_description(&sdp, "answer", &fingerprint).is_err());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn native_peers_negotiate_the_dosend_browser_data_channel_on_loopback() {
        let identity = LocalIdentity::load_or_create("WebRTC adapter test")
            .expect("test identity should be available");
        let expected = identity
            .fingerprint
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let mut sender = NativeWebRtcAdapter::new(&identity, Vec::new())
            .await
            .expect("sender peer should initialize");
        let mut receiver = NativeWebRtcAdapter::new(&identity, Vec::new())
            .await
            .expect("receiver peer should initialize");
        let offer = sender.create_offer().await.expect("offer should gather");
        let answer = receiver
            .accept_offer(&offer, &expected)
            .await
            .expect("receiver should accept the pinned offer");
        sender
            .apply_answer(&answer, &expected)
            .await
            .expect("sender should accept the pinned answer");
        let (sender_channel, receiver_channel) = tokio::join!(
            sender.wait_for_data_channel(),
            receiver.wait_for_data_channel()
        );
        let sender_channel = sender_channel.expect("sender channel should exist");
        let receiver_channel = receiver_channel.expect("receiver channel should arrive");
        wait_for_open(sender_channel.as_ref()).await;
        wait_for_open(receiver_channel.as_ref()).await;
        sender_channel
            .send_text("dosend adapter handshake")
            .await
            .expect("text frame should be sent");
        let received = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                if let Some(DataChannelEvent::OnMessage(message)) = receiver_channel.poll().await {
                    return String::from_utf8(message.data.to_vec()).ok();
                }
            }
        })
        .await
        .expect("message should arrive before timeout");
        assert_eq!(received.as_deref(), Some("dosend adapter handshake"));
        sender.close().await;
        receiver.close().await;
    }

    async fn wait_for_open(channel: &dyn DataChannel) {
        tokio::time::timeout(Duration::from_secs(15), async {
            loop {
                if matches!(channel.poll().await, Some(DataChannelEvent::OnOpen)) {
                    return;
                }
            }
        })
        .await
        .expect("data channel should open");
    }
}
