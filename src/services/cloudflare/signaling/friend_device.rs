use serde::Deserialize;
use uuid::Uuid;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FriendDevice {
    pub device_uid: Uuid,
    pub device_id: String,
    pub display_name: String,
    pub online: bool,
    pub key_hash: String,
    pub certificate_fingerprint: String,
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub candidates: Vec<String>,
}
