use serde::{Deserialize, Serialize};

const STORE: &str = "dosend-device-id-v1";
const LEGACY_STORE: &str = "firebase-device-id-v1";
const RECORD: &str = "registered-device";

#[derive(Serialize, Deserialize)]
struct StoredDeviceId {
    device_uid: String,
    device_id: String,
    key_hash: String,
    #[serde(default)]
    presence_sequence: u64,
}

pub(crate) fn save_device_id(uid: &str, device_id: &str, key_hash: &str) -> Result<(), String> {
    if !valid_device_id(device_id) || !valid_key_hash(key_hash) || uid.len() > 64 {
        return Err("invalid registered device identity".to_owned());
    }
    let presence_sequence = stored_records()
        .into_iter()
        .find(|(id, saved)| id == RECORD && saved.device_uid == uid && saved.key_hash == key_hash)
        .map_or(0, |(_, saved)| saved.presence_sequence);
    crate::services::transfer::persistence::save(
        STORE,
        RECORD,
        &StoredDeviceId {
            device_uid: uid.to_owned(),
            device_id: device_id.to_owned(),
            key_hash: key_hash.to_owned(),
            presence_sequence,
        },
    )?;
    crate::services::transfer::persistence::remove(LEGACY_STORE, RECORD);
    Ok(())
}

pub(crate) fn next_presence_sequence() -> Result<u64, String> {
    let local_uid = crate::services::transfer::persistence::local_identity_id()
        .ok_or_else(|| "local device identity unavailable".to_owned())?
        .to_string();
    let mut record = stored_records()
        .into_iter()
        .find(|(id, stored)| id == RECORD && stored.device_uid == local_uid)
        .map(|(_, stored)| stored)
        .ok_or_else(|| "public device id unavailable".to_owned())?;
    record.presence_sequence = record.presence_sequence.saturating_add(1);
    crate::services::transfer::persistence::save(STORE, RECORD, &record)?;
    crate::services::transfer::persistence::remove(LEGACY_STORE, RECORD);
    Ok(record.presence_sequence)
}

pub(crate) fn cached_device_id() -> Option<String> {
    let local_uid = crate::services::transfer::persistence::local_identity_id()?.to_string();
    stored_records()
        .into_iter()
        .find(|(id, record)| {
            id == RECORD
                && record.device_uid == local_uid
                && valid_device_id(&record.device_id)
                && valid_key_hash(&record.key_hash)
        })
        .map(|(_, record)| record.device_id)
}

fn stored_records() -> Vec<(String, StoredDeviceId)> {
    let mut records = crate::services::transfer::persistence::load_all::<StoredDeviceId>(STORE);
    if records.is_empty() {
        records = crate::services::transfer::persistence::load_all::<StoredDeviceId>(LEGACY_STORE);
    }
    records
}

pub fn normalize_device_id(value: &str) -> Option<String> {
    let compact = value.trim().to_ascii_uppercase().replace('-', "");
    if compact.len() != 8
        || !compact.bytes().all(|byte| {
            matches!(byte, b'0'..=b'9' | b'A'..=b'H' | b'J'..=b'K' | b'M'..=b'N' | b'P'..=b'T' | b'V'..=b'Z')
        })
    {
        return None;
    }
    Some(format!("{}-{}", &compact[..4], &compact[4..]))
}

fn valid_device_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 9
        && bytes[4] == b'-'
        && bytes.iter().enumerate().all(|(index, byte)| {
            index == 4
                || matches!(*byte, b'0'..=b'9' | b'A'..=b'H' | b'J'..=b'K' | b'M'..=b'N' | b'P'..=b'T' | b'V'..=b'Z')
        })
}

fn valid_key_hash(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::valid_device_id;

    #[test]
    fn validates_crockford_device_ids() {
        assert!(valid_device_id("01AB-CDE9"));
        assert!(!valid_device_id("01AB-CDEI"));
        assert!(!valid_device_id("01ABCDE9"));
        assert!(!valid_device_id("01AB-CDE9-extra"));
        assert_eq!(
            super::normalize_device_id("abcef234"),
            Some("ABCE-F234".to_owned())
        );
        assert_eq!(super::normalize_device_id("ABCI-F234"), None);
    }
}
