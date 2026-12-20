//! Encrypted, bounded local records for resumable transfer sessions.
use std::sync::Mutex;
#[cfg(test)]
use std::{collections::HashMap, sync::OnceLock};

use ring::{
    aead,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Serialize, de::DeserializeOwned};

const MAX_RECORDS: usize = 128;
static STORE_LOCK: Mutex<()> = Mutex::new(());
#[cfg(test)]
static TEST_STORE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

#[cfg(not(test))]
mod native_store;

pub(crate) fn initialize() -> Result<(), String> {
    #[cfg(not(test))]
    {
        native_store::initialize()
    }
    #[cfg(test)]
    {
        Ok(())
    }
}

pub(crate) fn local_identity_id() -> Option<uuid::Uuid> {
    #[cfg(not(test))]
    {
        native_store::identity()
    }
    #[cfg(test)]
    {
        crate::services::discovery::identity::LocalIdentity::load_or_create("Dosend")
            .ok()
            .map(|identity| identity.id)
    }
}

pub(crate) fn save<T: Serialize>(namespace: &str, id: &str, record: &T) -> Result<(), String> {
    validate(namespace, id)?;
    let _guard = STORE_LOCK
        .lock()
        .map_err(|_| "session storage lock unavailable")?;
    let mut ids = read_ids(namespace)?;
    let is_new = !ids.iter().any(|saved| saved == id);
    if is_new && ids.len() >= MAX_RECORDS {
        return Err("too many resumable transfer sessions".into());
    }
    let plaintext = serde_json::to_vec(record).map_err(|error| error.to_string())?;
    let encrypted = encrypt(namespace, id, plaintext)?;
    let mut changes = vec![(record_key(namespace, id), Some(encrypted))];
    if is_new {
        ids.push(id.to_owned());
        changes.push((
            index_key(namespace),
            Some(serde_json::to_string(&ids).map_err(|error| error.to_string())?),
        ));
    }
    write(changes)
}

#[cfg(test)]
pub(crate) fn load<T: DeserializeOwned>(namespace: &str, id: &str) -> Result<Option<T>, String> {
    validate(namespace, id)?;
    let _guard = STORE_LOCK
        .lock()
        .map_err(|_| "session storage lock unavailable")?;
    let Some(value) = get(&record_key(namespace, id))? else {
        return Ok(None);
    };
    let plaintext = decrypt(namespace, id, &value)?;
    serde_json::from_slice(&plaintext)
        .map(Some)
        .map_err(|error| format!("invalid transfer session record: {error}"))
}

pub(crate) fn load_all<T: DeserializeOwned>(namespace: &str) -> Vec<(String, T)> {
    let Ok(_guard) = STORE_LOCK.lock() else {
        return Vec::new();
    };
    read_ids(namespace)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|id| {
            let value = get(&record_key(namespace, &id)).ok()??;
            decrypt(namespace, &id, &value)
                .ok()
                .and_then(|plain| serde_json::from_slice(&plain).ok())
                .map(|record| (id, record))
        })
        .collect()
}

pub(crate) fn remove(namespace: &str, id: &str) {
    if validate(namespace, id).is_err() {
        return;
    }
    let Ok(_guard) = STORE_LOCK.lock() else {
        return;
    };
    if let Ok(mut ids) = read_ids(namespace) {
        ids.retain(|saved| saved != id);
        if let Ok(value) = serde_json::to_string(&ids) {
            let _ = write(vec![
                (record_key(namespace, id), None),
                (index_key(namespace), Some(value)),
            ]);
        }
    }
}

fn read_ids(namespace: &str) -> Result<Vec<String>, String> {
    let Some(value) = get(&index_key(namespace))? else {
        return Ok(Vec::new());
    };
    let ids = serde_json::from_str::<Vec<String>>(&value).map_err(|error| error.to_string())?;
    if ids.len() > MAX_RECORDS || ids.iter().any(|id| validate(namespace, id).is_err()) {
        return Err("invalid resumable session index".into());
    }
    Ok(ids)
}

fn encrypt(namespace: &str, id: &str, mut plaintext: Vec<u8>) -> Result<String, String> {
    let key_bytes = encryption_key()?;
    let key = aead::LessSafeKey::new(
        aead::UnboundKey::new(&aead::AES_256_GCM, &key_bytes)
            .map_err(|_| "session encryption unavailable")?,
    );
    let mut nonce = [0_u8; 12];
    SystemRandom::new()
        .fill(&mut nonce)
        .map_err(|_| "secure random unavailable")?;
    key.seal_in_place_append_tag(
        aead::Nonce::assume_unique_for_key(nonce),
        aead::Aad::from(aad(namespace, id)),
        &mut plaintext,
    )
    .map_err(|_| "session encryption failed")?;
    Ok(hex(&[nonce.as_slice(), plaintext.as_slice()].concat()))
}

fn decrypt(namespace: &str, id: &str, value: &str) -> Result<Vec<u8>, String> {
    let bytes = unhex(value).ok_or("invalid encrypted session")?;
    if bytes.len() < 12 + aead::AES_256_GCM.tag_len() {
        return Err("truncated encrypted session".into());
    }
    let (nonce, ciphertext) = bytes.split_at(12);
    let nonce: [u8; 12] = nonce.try_into().map_err(|_| "invalid session nonce")?;
    let key_bytes = encryption_key()?;
    let key = aead::LessSafeKey::new(
        aead::UnboundKey::new(&aead::AES_256_GCM, &key_bytes)
            .map_err(|_| "session encryption unavailable")?,
    );
    let mut plaintext = ciphertext.to_vec();
    let opened = key
        .open_in_place(
            aead::Nonce::assume_unique_for_key(nonce),
            aead::Aad::from(aad(namespace, id)),
            &mut plaintext,
        )
        .map_err(|_| "session authentication failed")?;
    Ok(opened.to_vec())
}

fn encryption_key() -> Result<[u8; 32], String> {
    #[cfg(not(test))]
    {
        native_store::encryption_key()
    }
    #[cfg(test)]
    {
        let identity =
            crate::services::discovery::identity::LocalIdentity::load_or_create("Dosend")?;
        Ok(blake3::derive_key(
            "dosend encrypted transfer session store v1",
            &identity.private_key_der,
        ))
    }
}

fn aad(namespace: &str, id: &str) -> Vec<u8> {
    format!("dosend-session-v1:{namespace}:{id}").into_bytes()
}
fn index_key(namespace: &str) -> String {
    format!("dosend.session-index.{namespace}.v1")
}
fn record_key(namespace: &str, id: &str) -> String {
    format!("dosend.session.{namespace}.{id}.v1")
}

fn validate(namespace: &str, id: &str) -> Result<(), String> {
    let valid = |part: &str| {
        !part.is_empty()
            && part.len() <= 64
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    };
    if valid(namespace) && valid(id) {
        Ok(())
    } else {
        Err("invalid session record key".into())
    }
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

fn unhex(value: &str) -> Option<Vec<u8>> {
    if value.len() & 1 != 0 || value.len() > 4 * 1024 * 1024 {
        return None;
    }
    let bytes = value.as_bytes();
    (0..bytes.len() / 2)
        .map(|index| {
            let offset = index * 2;
            Some((digit(bytes[offset])? << 4) | digit(bytes[offset + 1])?)
        })
        .collect()
}

fn digit(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        _ => None,
    }
}

#[cfg(test)]
fn get(key: &str) -> Result<Option<String>, String> {
    Ok(TEST_STORE
        .get_or_init(Default::default)
        .lock()
        .map_err(|_| "test storage lock unavailable")?
        .get(key)
        .cloned())
}
#[cfg(not(test))]
fn get(key: &str) -> Result<Option<String>, String> {
    native_store::get(key)
}

#[cfg(test)]
fn write(changes: Vec<(String, Option<String>)>) -> Result<(), String> {
    let mut records = TEST_STORE
        .get_or_init(Default::default)
        .lock()
        .map_err(|_| "test storage lock unavailable")?;
    for (key, value) in changes {
        if let Some(value) = value {
            records.insert(key, value);
        } else {
            records.remove(&key);
        }
    }
    Ok(())
}
#[cfg(not(test))]
fn write(changes: Vec<(String, Option<String>)>) -> Result<(), String> {
    native_store::write(changes)
}

#[cfg(test)]
mod tests {
    use serde::{Deserialize, Serialize};

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct SecretRecord {
        token: String,
        progress: u64,
    }

    #[test]
    fn session_records_are_authenticated_and_indexed() {
        let record = SecretRecord {
            token: "sensitive-token".into(),
            progress: 42,
        };
        super::save("test", "session-1", &record).unwrap();
        let stored = super::get(&super::record_key("test", "session-1"))
            .unwrap()
            .unwrap();
        assert!(!stored.contains("sensitive-token"));
        assert_eq!(
            super::load::<SecretRecord>("test", "session-1").unwrap(),
            Some(record)
        );
        assert_eq!(super::load_all::<SecretRecord>("test").len(), 1);
        super::remove("test", "session-1");
        assert!(
            super::load::<SecretRecord>("test", "session-1")
                .unwrap()
                .is_none()
        );
    }
}
