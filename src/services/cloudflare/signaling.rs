use std::time::Duration;

use reqwest::{Client, Method, Response, header};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::{connect_async, tungstenite::client::IntoClientRequest};
use url::Url;
use uuid::Uuid;

use crate::services::discovery::identity::LocalIdentity;

use super::{CloudflareSession, config::CloudflareConfig};

pub type InboxSocket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

mod transfer;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(12);
const FRIEND_DECISION_TIMEOUT: Duration = Duration::from_secs(45);
const MAX_RESPONSE_BYTES: usize = 64 * 1024;

#[derive(Clone)]
pub struct SignalingClient {
    client: Client,
    base: Url,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignalingItem {
    pub id: u64,
    pub name: String,
    pub kind: String,
    pub size_bytes: Option<u64>,
    pub mime_type: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisteredDevice {
    pub device_uid: String,
    pub device_id: String,
    pub key_hash: String,
    pub certificate_fingerprint: String,
}

mod friend_device;
pub use friend_device::FriendDevice;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FriendRequest {
    pub id: Uuid,
    pub device_uid: Uuid,
    pub device_id: String,
    pub display_name: String,
    pub online: bool,
    pub state: String,
    pub expires_at: u64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedRequest {
    pub request_id: String,
    pub expires_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignalingError(pub String);

impl SignalingClient {
    pub fn new(config: &CloudflareConfig) -> Result<Self, SignalingError> {
        let client = Client::builder()
            .connect_timeout(REQUEST_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|error| {
                log::warn!("Cloudflare HTTP client initialization failed: {error}");
                SignalingError("signaling_client_init_failed".to_owned())
            })?;
        Ok(Self {
            client,
            base: config.signaling_url.clone(),
        })
    }

    pub async fn register(
        &self,
        identity: &LocalIdentity,
    ) -> Result<(RegisteredDevice, CloudflareSession), SignalingError> {
        let public_key = identity
            .signaling_public_key()
            .map_err(|code| SignalingError(code.to_owned()))?;
        let challenge_body = serde_json::json!({
            "deviceUid": identity.id.to_string(),
            "publicKey": hex(&public_key),
            "certificateFingerprint": hex(&identity.fingerprint),
            "preferredDeviceId": super::cached_device_id(),
        });
        let request = self.client.post(self.endpoint("v1/device/challenge")?);
        let challenge: RegistrationChallenge = self
            .decode(
                request
                    .json(&challenge_body)
                    .send()
                    .await
                    .map_err(transport)?,
            )
            .await?;
        let signature = identity
            .sign_signaling(challenge.signing_text.as_bytes())
            .map_err(|code| SignalingError(code.to_owned()))?;
        let body = serde_json::json!({
            "deviceUid": identity.id.to_string(),
            "signature": hex(&signature),
        });
        let request = self.client.post(self.endpoint("v1/device/register")?);
        let response: RegistrationResponse = self
            .decode(request.json(&body).send().await.map_err(transport)?)
            .await?;
        let registered = RegisteredDevice {
            device_uid: response.device_uid,
            device_id: response.device_id,
            key_hash: response.key_hash,
            certificate_fingerprint: response.certificate_fingerprint,
        };
        if registered.device_uid != identity.id.to_string()
            || !valid_device_id(&registered.device_id)
            || !valid_hash(&registered.key_hash)
            || registered.certificate_fingerprint != hex(&identity.fingerprint)
            || response.expires_at <= chrono::Utc::now().timestamp_millis().max(0) as u64
        {
            return Err(SignalingError("signaling_invalid_response".to_owned()));
        }
        let session = CloudflareSession::create(
            &registered.device_uid,
            &response.access_token,
            response.expires_at,
        )
        .map_err(|code| SignalingError(code.to_owned()))?;
        session
            .persist()
            .map_err(|_| SignalingError("cloudflare_session_storage".to_owned()))?;
        Ok((registered, session))
    }

    pub async fn update_presence(
        &self,
        session: &CloudflareSession,
        identity: &LocalIdentity,
        sequence: u64,
        display_name: &str,
        candidates: &[String],
    ) -> Result<(), SignalingError> {
        let body = serde_json::json!({
            "sequence": sequence,
            "displayName": display_name,
            "platform": identity.platform,
            "candidates": candidates,
        });
        self.signed_json::<AckResponse>(Method::POST, "v1/presence", session, identity, &body)
            .await
            .map(|_| ())
    }

    pub async fn stop_presence(
        &self,
        session: &CloudflareSession,
        identity: &LocalIdentity,
        sequence: u64,
    ) -> Result<(), SignalingError> {
        let body = serde_json::json!({ "sequence": sequence });
        self.signed_json::<AckResponse>(Method::POST, "v1/presence/stop", session, identity, &body)
            .await
            .map(|_| ())
    }

    pub async fn request_friend(
        &self,
        session: &CloudflareSession,
        identity: &LocalIdentity,
        device_id: &str,
    ) -> Result<(), SignalingError> {
        self.signed_json::<AckResponse>(
            Method::POST,
            "v1/friends/request",
            session,
            identity,
            &serde_json::json!({ "deviceId": device_id }),
        )
        .await
        .map(|_| ())
    }

    pub async fn list_friends(
        &self,
        session: &CloudflareSession,
        identity: &LocalIdentity,
    ) -> Result<Vec<FriendDevice>, SignalingError> {
        self.signed_empty::<FriendsResponse>(Method::GET, "v1/friends", session, identity)
            .await
            .map(|value| value.friends)
    }

    pub async fn list_friend_requests(
        &self,
        session: &CloudflareSession,
        identity: &LocalIdentity,
        incoming: bool,
    ) -> Result<Vec<FriendRequest>, SignalingError> {
        let direction = if incoming { "incoming" } else { "outgoing" };
        self.signed_empty::<FriendRequestsResponse>(
            Method::GET,
            &format!("v1/friends/requests/{direction}"),
            session,
            identity,
        )
        .await
        .map(|value| value.requests)
    }

    pub async fn decide_friend_request(
        &self,
        session: &CloudflareSession,
        identity: &LocalIdentity,
        request_id: Uuid,
        accepted: bool,
    ) -> Result<(), SignalingError> {
        self.signed_json_with_timeout::<AckResponse>(
            Method::POST,
            &format!("v1/friends/requests/{request_id}/decision"),
            session,
            identity,
            &serde_json::json!({ "accepted": accepted }),
            FRIEND_DECISION_TIMEOUT,
        )
        .await
        .map(|_| ())
    }

    pub async fn cancel_friend_request(
        &self,
        session: &CloudflareSession,
        identity: &LocalIdentity,
        request_id: Uuid,
    ) -> Result<(), SignalingError> {
        self.signed_json::<AckResponse>(
            Method::POST,
            &format!("v1/friends/requests/{request_id}/cancel"),
            session,
            identity,
            &serde_json::json!({}),
        )
        .await
        .map(|_| ())
    }

    pub async fn remove_friend(
        &self,
        session: &CloudflareSession,
        identity: &LocalIdentity,
        friend_uid: Uuid,
    ) -> Result<(), SignalingError> {
        self.signed_empty::<AckResponse>(
            Method::DELETE,
            &format!("v1/friends/{friend_uid}"),
            session,
            identity,
        )
        .await
        .map(|_| ())
    }

    pub async fn block_device(
        &self,
        session: &CloudflareSession,
        identity: &LocalIdentity,
        device_uid: Uuid,
        blocked: bool,
    ) -> Result<(), SignalingError> {
        let path = if blocked {
            "v1/blocks"
        } else {
            "v1/blocks/remove"
        };
        self.signed_json::<AckResponse>(
            Method::POST,
            path,
            session,
            identity,
            &serde_json::json!({ "blockedUid": device_uid }),
        )
        .await
        .map(|_| ())
    }

    pub async fn open_inbox(
        &self,
        session: &CloudflareSession,
        identity: &LocalIdentity,
    ) -> Result<InboxSocket, SignalingError> {
        let mut endpoint = self.endpoint("v1/inbox")?;
        endpoint
            .set_scheme("wss")
            .map_err(|_| SignalingError("signaling_path_invalid".to_owned()))?;
        let (nonce, sent_at, signature) =
            signed_proof(identity, Method::GET, endpoint.path(), &[])?;
        let mut request = endpoint
            .as_str()
            .into_client_request()
            .map_err(|_| SignalingError("inbox_websocket_invalid".to_owned()))?;
        let headers = request.headers_mut();
        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_str(&format!("Bearer {}", session.authorization_token()))
                .map_err(|_| SignalingError("inbox_websocket_invalid".to_owned()))?,
        );
        headers.insert(
            "x-dosend-device",
            HeaderValue::from_str(&identity.id.to_string())
                .map_err(|_| SignalingError("inbox_websocket_invalid".to_owned()))?,
        );
        headers.insert(
            "x-dosend-nonce",
            HeaderValue::from_str(&nonce)
                .map_err(|_| SignalingError("inbox_websocket_invalid".to_owned()))?,
        );
        headers.insert(
            "x-dosend-time",
            HeaderValue::from_str(&sent_at.to_string())
                .map_err(|_| SignalingError("inbox_websocket_invalid".to_owned()))?,
        );
        headers.insert(
            "x-dosend-signature",
            HeaderValue::from_str(&signature)
                .map_err(|_| SignalingError("inbox_websocket_invalid".to_owned()))?,
        );
        let (socket, _) = tokio::time::timeout(REQUEST_TIMEOUT, connect_async(request))
            .await
            .map_err(|_| SignalingError("signaling_timeout".to_owned()))?
            .map_err(|_| SignalingError("inbox_websocket_unavailable".to_owned()))?;
        Ok(socket)
    }

    pub async fn acknowledge_inbox(
        &self,
        session: &CloudflareSession,
        identity: &LocalIdentity,
        event_id: Uuid,
    ) -> Result<(), SignalingError> {
        self.signed_json::<AckResponse>(
            Method::POST,
            "v1/inbox/ack",
            session,
            identity,
            &serde_json::json!({ "eventId": event_id }),
        )
        .await
        .map(|_| ())
    }

    async fn signed_json<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        session: &CloudflareSession,
        identity: &LocalIdentity,
        value: &impl Serialize,
    ) -> Result<T, SignalingError> {
        self.signed_json_with_timeout(method, path, session, identity, value, REQUEST_TIMEOUT)
            .await
    }

    async fn signed_json_with_timeout<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        session: &CloudflareSession,
        identity: &LocalIdentity,
        value: &impl Serialize,
        timeout: Duration,
    ) -> Result<T, SignalingError> {
        let url = self.endpoint(path)?;
        let body = serde_json::to_vec(value)
            .map_err(|_| SignalingError("signaling_invalid_request".to_owned()))?;
        if body.len() > 32768 {
            return Err(SignalingError("signaling_request_too_large".to_owned()));
        }
        let (nonce, sent_at, signature) =
            signed_proof(identity, method.clone(), url.path(), &body)?;
        let response = self
            .client
            .request(method, url)
            .timeout(timeout)
            .bearer_auth(session.authorization_token())
            .header("x-dosend-device", identity.id.to_string())
            .header("x-dosend-nonce", nonce)
            .header("x-dosend-time", sent_at)
            .header("x-dosend-signature", signature)
            .header(header::CONTENT_TYPE, "application/json")
            .body(body)
            .send()
            .await
            .map_err(transport)?;
        self.decode(response).await
    }

    async fn signed_empty<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        session: &CloudflareSession,
        identity: &LocalIdentity,
    ) -> Result<T, SignalingError> {
        let url = self.endpoint(path)?;
        let (nonce, sent_at, signature) = signed_proof(identity, method.clone(), url.path(), &[])?;
        let response = self
            .client
            .request(method, url)
            .bearer_auth(session.authorization_token())
            .header("x-dosend-device", identity.id.to_string())
            .header("x-dosend-nonce", nonce)
            .header("x-dosend-time", sent_at)
            .header("x-dosend-signature", signature)
            .send()
            .await
            .map_err(transport)?;
        self.decode(response).await
    }

    async fn decode<T: DeserializeOwned>(&self, response: Response) -> Result<T, SignalingError> {
        let status = response.status();
        let bytes = bounded_bytes(response).await?;
        if !status.is_success() {
            return Err(error_code(&bytes, status.as_u16()));
        }
        serde_json::from_slice(&bytes)
            .map_err(|_| SignalingError("signaling_invalid_response".to_owned()))
    }

    fn endpoint(&self, path: &str) -> Result<Url, SignalingError> {
        if path.starts_with('/')
            || path
                .split('/')
                .any(|part| part.is_empty() || part == "." || part == "..")
        {
            return Err(SignalingError("signaling_path_invalid".to_owned()));
        }
        self.base
            .join(path)
            .map_err(|_| SignalingError("signaling_path_invalid".to_owned()))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RegistrationChallenge {
    signing_text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RegistrationResponse {
    device_uid: String,
    device_id: String,
    key_hash: String,
    certificate_fingerprint: String,
    access_token: String,
    expires_at: u64,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct AckResponse {}

#[derive(Deserialize)]
struct FriendsResponse {
    friends: Vec<FriendDevice>,
}

#[derive(Deserialize)]
struct FriendRequestsResponse {
    requests: Vec<FriendRequest>,
}

fn valid_device_id(value: &str) -> bool {
    let Some((left, right)) = value.split_once('-') else {
        return false;
    };
    left.len() == 4 && right.len() == 4 && value.len() == 9
        && value.bytes().filter(|byte| *byte != b'-').all(|byte| matches!(byte, b'0'..=b'9' | b'A'..=b'H' | b'J'..=b'K' | b'M'..=b'N' | b'P'..=b'T' | b'V'..=b'Z'))
}

fn valid_hash(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn signed_proof(
    identity: &LocalIdentity,
    method: Method,
    path: &str,
    body: &[u8],
) -> Result<(String, i64, String), SignalingError> {
    let sent_at = chrono::Utc::now().timestamp_millis();
    let nonce = Uuid::new_v4().to_string();
    let hash = hex(&Sha256::digest(body));
    let message = format!(
        "dosend-api-v1\n{}\n{path}\n{sent_at}\n{nonce}\n{hash}",
        method.as_str()
    );
    let signature = identity
        .sign_signaling(message.as_bytes())
        .map_err(|code| SignalingError(code.to_owned()))?;
    Ok((nonce, sent_at, hex(&signature)))
}

async fn bounded_bytes(mut response: Response) -> Result<Vec<u8>, SignalingError> {
    if response
        .content_length()
        .is_some_and(|length| length > MAX_RESPONSE_BYTES as u64)
    {
        return Err(SignalingError("signaling_response_too_large".to_owned()));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(transport)? {
        if bytes.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
            return Err(SignalingError("signaling_response_too_large".to_owned()));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn error_code(bytes: &[u8], status: u16) -> SignalingError {
    #[derive(Deserialize)]
    struct Body {
        error: Option<String>,
    }
    let code = serde_json::from_slice::<Body>(bytes)
        .ok()
        .and_then(|body| body.error)
        .filter(|value| {
            value.len() <= 64
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte == b'_' || byte.is_ascii_digit())
        })
        .unwrap_or_else(|| format!("signaling_http_{status}"));
    SignalingError(code)
}

fn transport(error: reqwest::Error) -> SignalingError {
    let code = if error.is_timeout() {
        "signaling_timeout"
    } else if error.is_connect() {
        "signaling_connect"
    } else if error.is_builder() {
        "signaling_request_build"
    } else {
        "signaling_transport"
    };
    log::warn!(
        "Cloudflare signaling request failed ({code}): {}",
        error.without_url()
    );
    SignalingError(code.to_owned())
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut value = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        value.push(DIGITS[(byte >> 4) as usize] as char);
        value.push(DIGITS[(byte & 15) as usize] as char);
    }
    value
}

#[cfg(test)]
mod tests {
    use super::hex;

    #[test]
    fn hex_encodes_p256_public_material_without_padding() {
        assert_eq!(hex(&[0, 15, 128, 255]), "000f80ff");
    }
}
