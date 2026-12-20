//! Capture NSH-only context once; workers use this bounded, atomic file store.
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

use nsh_core::storage::Storage;
use uuid::Uuid;

const MAX_STORE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_KEYS: usize = 258; // Two indices and up to 128 records per direction.
static STORE: OnceLock<NativeStore> = OnceLock::new();

struct NativeStore {
    path: PathBuf,
    identity: Uuid,
    key: [u8; 32],
    legacy: BTreeMap<String, String>,
    records: Mutex<Option<BTreeMap<String, String>>>,
}

/// Must run on the NSH engine thread before starting any transfer workers.
pub(super) fn initialize() -> Result<(), String> {
    if STORE.get().is_some() {
        return Ok(());
    }
    let directory = nsh_core::element::data_dir().ok_or("session data directory unavailable")?;
    let identity = crate::services::discovery::identity::LocalIdentity::load_or_create("Dosend")?;
    let key = blake3::derive_key(
        "dosend encrypted transfer session store v1",
        &identity.private_key_der,
    );
    // Keep existing encrypted records readable without calling Storage from workers.
    let legacy = Storage::get_all_keys()
        .into_iter()
        .filter(|key| {
            key.starts_with("dosend.session.") || key.starts_with("dosend.session-index.")
        })
        .filter_map(|key| Storage::get_item(&key).map(|value| (key, value)))
        .collect();
    let _ = STORE.set(NativeStore {
        path: directory.join("transfer-sessions-v1.json"),
        identity: identity.id,
        key,
        legacy,
        records: Mutex::new(None),
    });
    Ok(())
}

fn store() -> Result<&'static NativeStore, String> {
    STORE
        .get()
        .ok_or_else(|| "session storage was not initialized on the engine thread".into())
}

pub(super) fn identity() -> Option<Uuid> {
    STORE.get().map(|store| store.identity)
}

pub(super) fn encryption_key() -> Result<[u8; 32], String> {
    Ok(store()?.key)
}

fn with_records<T>(
    run: impl FnOnce(&NativeStore, &mut BTreeMap<String, String>) -> Result<T, String>,
) -> Result<T, String> {
    let store = store()?;
    let mut records = store
        .records
        .lock()
        .map_err(|_| "session file lock unavailable")?;
    if records.is_none() {
        let loaded = match fs::File::open(&store.path) {
            Ok(file) => {
                let mut bytes = Vec::new();
                file.take(MAX_STORE_BYTES + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|_| "session file read failed")?;
                if bytes.len() as u64 > MAX_STORE_BYTES {
                    return Err("session file too large".into());
                }
                serde_json::from_slice::<BTreeMap<String, String>>(&bytes)
                    .map_err(|_| "invalid session file")?
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => store.legacy.clone(),
            Err(_) => return Err("session file unavailable".into()),
        };
        if loaded.len() > MAX_KEYS {
            return Err("too many session records".into());
        }
        *records = Some(loaded);
    }
    run(store, records.as_mut().ok_or("session file unavailable")?)
}

pub(super) fn get(key: &str) -> Result<Option<String>, String> {
    with_records(|_, records| Ok(records.get(key).cloned()))
}

pub(super) fn write(changes: Vec<(String, Option<String>)>) -> Result<(), String> {
    with_records(|store, records| {
        let mut next = records.clone();
        for (key, value) in changes {
            if let Some(value) = value {
                next.insert(key, value);
            } else {
                next.remove(&key);
            }
        }
        commit(store, records, next)
    })
}

fn commit(
    store: &NativeStore,
    records: &mut BTreeMap<String, String>,
    next: BTreeMap<String, String>,
) -> Result<(), String> {
    if next.len() > MAX_KEYS {
        return Err("too many session records".into());
    }
    let bytes = serde_json::to_vec(&next).map_err(|_| "session serialization failed")?;
    if bytes.len() as u64 > MAX_STORE_BYTES {
        return Err("session file too large".into());
    }
    let directory = store.path.parent().ok_or("session directory unavailable")?;
    fs::create_dir_all(directory).map_err(|_| "session directory unavailable")?;
    let temporary = directory.join(format!(".dosend-sessions-{}.tmp", Uuid::new_v4()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = (|| {
        let mut file = options.open(&temporary)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, &store.path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
        return Err("session file commit failed".into());
    }
    *records = next;
    Ok(())
}
