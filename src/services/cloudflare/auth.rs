use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

const SESSION_STORE: &str = "cloudflare-device-session-v1";

#[derive(Clone, Debug)]
pub struct CloudflareSession {
    device_uid: String,
    access_token: String,
    expires_at: SystemTime,
}

#[derive(Serialize, Deserialize)]
struct StoredSession {
    device_uid: String,
    access_token: String,
    expires_at_ms: u64,
}

impl CloudflareSession {
    pub(crate) fn create(
        device_uid: &str,
        access_token: &str,
        expires_at_ms: u64,
    ) -> Result<Self, &'static str> {
        if device_uid.len() != 36
            || access_token.len() != 43
            || !access_token
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
        {
            return Err("cloudflare_session_invalid");
        }
        let expires_at = UNIX_EPOCH
            .checked_add(Duration::from_millis(expires_at_ms))
            .ok_or("cloudflare_session_invalid")?;
        Ok(Self {
            device_uid: device_uid.to_owned(),
            access_token: access_token.to_owned(),
            expires_at,
        })
    }

    pub(crate) fn authorization_token(&self) -> &str {
        &self.access_token
    }

    pub(crate) fn refresh_in(&self) -> Duration {
        self.expires_at
            .duration_since(SystemTime::now())
            .unwrap_or_default()
    }

    pub(crate) fn persist(&self) -> Result<(), String> {
        let expires_at_ms = self
            .expires_at
            .duration_since(UNIX_EPOCH)
            .map_err(|_| "cloudflare_session_invalid")?
            .as_millis();
        let expires_at_ms =
            u64::try_from(expires_at_ms).map_err(|_| "cloudflare_session_invalid")?;
        crate::services::transfer::persistence::save(
            SESSION_STORE,
            &self.device_uid,
            &StoredSession {
                device_uid: self.device_uid.clone(),
                access_token: self.access_token.clone(),
                expires_at_ms,
            },
        )
    }

    pub(crate) fn load(device_uid: &str) -> Result<Option<Self>, String> {
        let stored =
            crate::services::transfer::persistence::load_all::<StoredSession>(SESSION_STORE)
                .into_iter()
                .find(|(id, record)| id == device_uid && record.device_uid == device_uid)
                .map(|(_, record)| record);
        let Some(stored) = stored else {
            return Ok(None);
        };
        let session = Self::create(device_uid, &stored.access_token, stored.expires_at_ms)
            .map_err(str::to_owned)?;
        Ok((session.refresh_in() > Duration::from_secs(60)).then_some(session))
    }
}
