use ring::{
    hmac, pbkdf2,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    num::NonZeroU32,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

#[cfg(not(test))]
const PIN_KEY: &str = "dosend.pin_verifier.v1";
const PIN_ITERATIONS: u32 = 600_000;
const SALT_BYTES: usize = 16;
const HASH_BYTES: usize = 32;
const CHALLENGE_LIFETIME: Duration = Duration::from_secs(60);
const ATTEMPT_WINDOW: Duration = Duration::from_secs(5 * 60);
const LOCKOUT: Duration = Duration::from_secs(60);
const MAX_FAILED_ATTEMPTS: u8 = 5;
const MAX_CHALLENGES: usize = 256;
static PIN_LOCK: Mutex<()> = Mutex::new(());
static PIN_RUNTIME: OnceLock<Mutex<PinRuntime>> = OnceLock::new();
static PIN_VERIFIER_CACHE: Mutex<Option<Option<PinVerifier>>> = Mutex::new(None);

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PinVerifier {
    version: u8,
    salt_hex: String,
    verifier_hex: String,
}

pub struct PreparedPinVerifier(PinVerifier);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PinChallenge {
    pub challenge_id: Uuid,
    pub request_id: Uuid,
    pub sender_id: Uuid,
    pub recipient_id: Uuid,
    pub nonce_hex: String,
    pub salt_hex: String,
    pub iterations: u32,
    pub expires_at_unix_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinChallengeError {
    NotConfigured,
    Invalid,
    Expired,
    RateLimited,
    Unavailable,
}

struct BoundChallenge {
    public: PinChallenge,
    fingerprint: [u8; 32],
    nonce: [u8; 32],
    expires: Instant,
    verified_proof: Option<String>,
}

#[derive(Default)]
struct PeerAttempts {
    started: Option<Instant>,
    failed: u8,
    locked_until: Option<Instant>,
}

#[derive(Default)]
struct PinRuntime {
    challenges: HashMap<Uuid, BoundChallenge>,
    by_request: HashMap<(Uuid, Uuid, Uuid, [u8; 32]), Uuid>,
    peer_attempts: HashMap<[u8; 32], PeerAttempts>,
    global_failures: VecDeque<Instant>,
    global_locked_until: Option<Instant>,
}

pub fn valid_pin(pin: &str) -> bool {
    pin.len() == 6 && pin.bytes().all(|byte| byte.is_ascii_digit())
}

pub fn configure_pin(pin: &str) -> Result<(), String> {
    let verifier = prepare_pin_verifier(pin)?;
    persist_pin_verifier(verifier)
}

pub fn prepare_pin_verifier(pin: &str) -> Result<PreparedPinVerifier, String> {
    if !valid_pin(pin) {
        return Err("pin_invalid".to_owned());
    }
    let mut salt = [0_u8; SALT_BYTES];
    SystemRandom::new()
        .fill(&mut salt)
        .map_err(|_| "pin random source unavailable")?;
    let mut verifier = [0_u8; HASH_BYTES];
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        NonZeroU32::new(PIN_ITERATIONS).ok_or("pin work factor invalid")?,
        &salt,
        pin.as_bytes(),
        &mut verifier,
    );
    Ok(PreparedPinVerifier(PinVerifier {
        version: 1,
        salt_hex: encode_hex(&salt),
        verifier_hex: encode_hex(&verifier),
    }))
}

pub fn persist_pin_verifier(prepared: PreparedPinVerifier) -> Result<(), String> {
    let _guard = PIN_LOCK.lock().map_err(|_| "pin storage unavailable")?;
    let record = prepared.0;
    #[cfg(not(test))]
    let value = serde_json::to_string(&record).map_err(|_| "pin storage failed")?;
    #[cfg(not(test))]
    nsh_core::storage::Storage::set_item(PIN_KEY, value)
        .map_err(|_| "pin storage failed".to_owned())?;
    if let Ok(mut cache) = PIN_VERIFIER_CACHE.lock() {
        *cache = Some(Some(record));
    }
    invalidate_pin_challenges();
    Ok(())
}

pub fn initialize() {
    let _ = load_verifier();
}

pub fn has_pin() -> bool {
    load_verifier().is_some_and(|record| valid_verifier(&record))
}

pub fn verify_pin(pin: &str) -> bool {
    if !valid_pin(pin) {
        return false;
    }
    let _guard = PIN_LOCK.lock().ok();
    let Some(record) = load_verifier() else {
        return false;
    };
    if record.version != 1 {
        return false;
    }
    let (Some(salt), Some(expected)) = (
        decode_hex(&record.salt_hex),
        decode_hex(&record.verifier_hex),
    ) else {
        return false;
    };
    if salt.len() != SALT_BYTES || expected.len() != HASH_BYTES {
        return false;
    }
    pbkdf2::verify(
        pbkdf2::PBKDF2_HMAC_SHA256,
        NonZeroU32::new(PIN_ITERATIONS).unwrap_or(NonZeroU32::MIN),
        &salt,
        pin.as_bytes(),
        &expected,
    )
    .is_ok()
}

pub fn begin_pin_challenge(
    request_id: Uuid,
    sender_id: Uuid,
    recipient_id: Uuid,
    fingerprint: [u8; 32],
) -> Result<PinChallenge, PinChallengeError> {
    let _pin_guard = PIN_LOCK
        .lock()
        .map_err(|_| PinChallengeError::Unavailable)?;
    let record = load_verifier().ok_or(PinChallengeError::NotConfigured)?;
    if !valid_verifier(&record) {
        return Err(PinChallengeError::Unavailable);
    }
    let now = Instant::now();
    let runtime = PIN_RUNTIME.get_or_init(|| Mutex::new(PinRuntime::default()));
    let mut runtime = runtime.lock().map_err(|_| PinChallengeError::Unavailable)?;
    prune_runtime(&mut runtime, now);
    enforce_rate_limit(&mut runtime, fingerprint, now)?;
    let binding = (request_id, sender_id, recipient_id, fingerprint);
    if let Some(id) = runtime.by_request.get(&binding)
        && let Some(challenge) = runtime.challenges.get(id)
        && challenge.expires > now
    {
        return Ok(challenge.public.clone());
    }
    if runtime.challenges.len() >= MAX_CHALLENGES {
        return Err(PinChallengeError::Unavailable);
    }
    let mut nonce = [0_u8; 32];
    SystemRandom::new()
        .fill(&mut nonce)
        .map_err(|_| PinChallengeError::Unavailable)?;
    let id = Uuid::new_v4();
    let public = PinChallenge {
        challenge_id: id,
        request_id,
        sender_id,
        recipient_id,
        nonce_hex: encode_hex(&nonce),
        salt_hex: record.salt_hex,
        iterations: PIN_ITERATIONS,
        expires_at_unix_ms: unix_time_ms().saturating_add(CHALLENGE_LIFETIME.as_millis() as u64),
    };
    runtime.by_request.insert(binding, id);
    runtime.challenges.insert(
        id,
        BoundChallenge {
            public: public.clone(),
            fingerprint,
            nonce,
            expires: now + CHALLENGE_LIFETIME,
            verified_proof: None,
        },
    );
    Ok(public)
}

pub fn pin_proof(pin: &str, challenge: &PinChallenge) -> Result<String, PinChallengeError> {
    if challenge.expires_at_unix_ms <= unix_time_ms() {
        return Err(PinChallengeError::Expired);
    }
    if !valid_pin(pin) || challenge.iterations != PIN_ITERATIONS {
        return Err(PinChallengeError::Invalid);
    }
    let salt = decode_hex(&challenge.salt_hex).ok_or(PinChallengeError::Invalid)?;
    let nonce = decode_hex(&challenge.nonce_hex).ok_or(PinChallengeError::Invalid)?;
    if salt.len() != SALT_BYTES || nonce.len() != 32 {
        return Err(PinChallengeError::Invalid);
    }
    let mut verifier = [0_u8; HASH_BYTES];
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        NonZeroU32::new(PIN_ITERATIONS).ok_or(PinChallengeError::Unavailable)?,
        &salt,
        pin.as_bytes(),
        &mut verifier,
    );
    let message = challenge_message(
        challenge.challenge_id,
        challenge.request_id,
        challenge.sender_id,
        challenge.recipient_id,
        &nonce,
    );
    Ok(encode_hex(
        hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, &verifier), &message).as_ref(),
    ))
}

pub fn verify_pin_challenge(
    challenge_id: Uuid,
    request_id: Uuid,
    sender_id: Uuid,
    recipient_id: Uuid,
    fingerprint: [u8; 32],
    proof_hex: &str,
) -> Result<(), PinChallengeError> {
    let _pin_guard = PIN_LOCK
        .lock()
        .map_err(|_| PinChallengeError::Unavailable)?;
    let now = Instant::now();
    let runtime = PIN_RUNTIME.get_or_init(|| Mutex::new(PinRuntime::default()));
    let mut runtime = runtime.lock().map_err(|_| PinChallengeError::Unavailable)?;
    prune_runtime(&mut runtime, now);
    enforce_rate_limit(&mut runtime, fingerprint, now)?;
    let challenge = runtime
        .challenges
        .get(&challenge_id)
        .ok_or(PinChallengeError::Expired)?;
    if challenge.expires <= now {
        return Err(PinChallengeError::Expired);
    }
    if challenge.fingerprint != fingerprint
        || challenge.public.request_id != request_id
        || challenge.public.sender_id != sender_id
        || challenge.public.recipient_id != recipient_id
    {
        return Err(PinChallengeError::Invalid);
    }
    if challenge.verified_proof.as_deref() == Some(proof_hex) {
        return Ok(());
    }
    let record = load_verifier().ok_or(PinChallengeError::NotConfigured)?;
    let verifier = decode_hex(&record.verifier_hex).ok_or(PinChallengeError::Unavailable)?;
    if verifier.len() != HASH_BYTES {
        return Err(PinChallengeError::Unavailable);
    }
    let message = challenge_message(
        challenge_id,
        request_id,
        sender_id,
        recipient_id,
        &challenge.nonce,
    );
    let proof = decode_hex(proof_hex).ok_or(PinChallengeError::Invalid)?;
    let valid = hmac::verify(
        &hmac::Key::new(hmac::HMAC_SHA256, &verifier),
        &message,
        &proof,
    )
    .is_ok();
    if !valid {
        record_pin_failure(&mut runtime, fingerprint, now);
        return Err(PinChallengeError::Invalid);
    }
    if let Some(challenge) = runtime.challenges.get_mut(&challenge_id) {
        challenge.verified_proof = Some(proof_hex.to_owned());
    }
    Ok(())
}

fn challenge_message(
    id: Uuid,
    request: Uuid,
    sender: Uuid,
    recipient: Uuid,
    nonce: &[u8],
) -> Vec<u8> {
    let mut message = format!("dosend-pin-v1|{id}|{request}|{sender}|{recipient}|").into_bytes();
    message.extend_from_slice(nonce);
    message
}

fn enforce_rate_limit(
    runtime: &mut PinRuntime,
    fingerprint: [u8; 32],
    now: Instant,
) -> Result<(), PinChallengeError> {
    if runtime.global_locked_until.is_some_and(|until| until > now)
        || runtime
            .peer_attempts
            .get(&fingerprint)
            .is_some_and(|attempts| attempts.locked_until.is_some_and(|until| until > now))
    {
        return Err(PinChallengeError::RateLimited);
    }
    Ok(())
}

fn record_pin_failure(runtime: &mut PinRuntime, fingerprint: [u8; 32], now: Instant) {
    runtime.global_failures.push_back(now);
    let attempts = runtime.peer_attempts.entry(fingerprint).or_default();
    if attempts
        .started
        .is_none_or(|started| now.duration_since(started) > ATTEMPT_WINDOW)
    {
        attempts.started = Some(now);
        attempts.failed = 0;
    }
    attempts.failed = attempts.failed.saturating_add(1);
    if attempts.failed >= MAX_FAILED_ATTEMPTS {
        attempts.locked_until = Some(now + LOCKOUT);
    }
    if runtime.global_failures.len() >= 25 {
        runtime.global_locked_until = Some(now + LOCKOUT);
    }
}

fn prune_runtime(runtime: &mut PinRuntime, now: Instant) {
    runtime
        .challenges
        .retain(|_, challenge| challenge.expires > now);
    runtime
        .by_request
        .retain(|_, id| runtime.challenges.contains_key(id));
    runtime.peer_attempts.retain(|_, attempts| {
        attempts.locked_until.is_some_and(|until| until > now)
            || attempts
                .started
                .is_some_and(|started| now.duration_since(started) <= ATTEMPT_WINDOW)
    });
    while runtime
        .global_failures
        .front()
        .is_some_and(|time| now.duration_since(*time) > ATTEMPT_WINDOW)
    {
        runtime.global_failures.pop_front();
    }
    if runtime
        .global_locked_until
        .is_some_and(|until| until <= now)
    {
        runtime.global_locked_until = None;
    }
}

fn unix_time_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u128::from(u64::MAX)) as u64)
        .unwrap_or_default()
}

pub fn remove_pin() -> Result<(), String> {
    let _guard = PIN_LOCK.lock().map_err(|_| "pin storage unavailable")?;
    #[cfg(not(test))]
    nsh_core::storage::Storage::remove_item(PIN_KEY);
    if let Ok(mut cache) = PIN_VERIFIER_CACHE.lock() {
        *cache = Some(None);
    }
    invalidate_pin_challenges();
    Ok(())
}

fn invalidate_pin_challenges() {
    if let Some(runtime) = PIN_RUNTIME.get()
        && let Ok(mut runtime) = runtime.lock()
    {
        runtime.challenges.clear();
        runtime.by_request.clear();
    }
}

fn load_verifier() -> Option<PinVerifier> {
    if let Ok(cache) = PIN_VERIFIER_CACHE.lock()
        && let Some(record) = cache.as_ref()
    {
        return record.clone();
    }
    #[cfg(test)]
    let record = None;
    #[cfg(not(test))]
    let record = nsh_core::storage::Storage::get_item(PIN_KEY)
        .and_then(|value| serde_json::from_str(&value).ok());
    if let Ok(mut cache) = PIN_VERIFIER_CACHE.lock() {
        *cache = Some(record.clone());
    }
    record
}

fn valid_verifier(record: &PinVerifier) -> bool {
    record.version == 1
        && decode_hex(&record.salt_hex).is_some_and(|salt| salt.len() == SALT_BYTES)
        && decode_hex(&record.verifier_hex).is_some_and(|verifier| verifier.len() == HASH_BYTES)
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut result = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        result.push(HEX[(byte >> 4) as usize] as char);
        result.push(HEX[(byte & 15) as usize] as char);
    }
    result
}

fn decode_hex(value: &str) -> Option<Vec<u8>> {
    if !value.len().is_multiple_of(2) || value.len() > 128 {
        return None;
    }
    value
        .as_bytes()
        .chunks(2)
        .map(|pair| {
            let high = (pair[0] as char).to_digit(16)? as u8;
            let low = (pair[1] as char).to_digit(16)? as u8;
            Some((high << 4) | low)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        PinChallengeError, begin_pin_challenge, configure_pin, decode_hex, encode_hex, pin_proof,
        remove_pin, valid_pin, verify_pin_challenge,
    };
    use uuid::Uuid;

    #[test]
    fn accepts_only_six_ascii_digits() {
        assert!(valid_pin("018204"));
        assert!(!valid_pin("12345"));
        assert!(!valid_pin("1234567"));
        assert!(!valid_pin("12ab56"));
        assert!(!valid_pin("１２３４５６"));
    }

    #[test]
    fn verifier_encoding_rejects_malformed_values() {
        assert_eq!(
            decode_hex(&encode_hex(&[0, 15, 16, 255])),
            Some(vec![0, 15, 16, 255])
        );
        assert_eq!(decode_hex("0"), None);
        assert_eq!(decode_hex("zz"), None);
    }

    #[test]
    fn challenge_binds_identity_and_rate_limits_wrong_pin_attempts() {
        configure_pin("123456").unwrap();
        let sender = Uuid::new_v4();
        let recipient = Uuid::new_v4();
        let request = Uuid::new_v4();
        let fingerprint = [31; 32];
        let challenge = begin_pin_challenge(request, sender, recipient, fingerprint).unwrap();
        let proof = pin_proof("123456", &challenge).unwrap();

        assert_eq!(
            verify_pin_challenge(
                challenge.challenge_id,
                Uuid::new_v4(),
                sender,
                recipient,
                fingerprint,
                &proof
            ),
            Err(PinChallengeError::Invalid)
        );
        assert_eq!(
            verify_pin_challenge(
                challenge.challenge_id,
                request,
                sender,
                recipient,
                fingerprint,
                &proof
            ),
            Ok(())
        );
        assert_eq!(
            verify_pin_challenge(
                challenge.challenge_id,
                request,
                sender,
                recipient,
                fingerprint,
                &proof
            ),
            Ok(())
        );

        let limited_fingerprint = [32; 32];
        for _ in 0..5 {
            let request = Uuid::new_v4();
            let challenge =
                begin_pin_challenge(request, sender, recipient, limited_fingerprint).unwrap();
            let wrong = pin_proof("654321", &challenge).unwrap();
            assert_eq!(
                verify_pin_challenge(
                    challenge.challenge_id,
                    request,
                    sender,
                    recipient,
                    limited_fingerprint,
                    &wrong
                ),
                Err(PinChallengeError::Invalid)
            );
        }
        assert_eq!(
            begin_pin_challenge(Uuid::new_v4(), sender, recipient, limited_fingerprint),
            Err(PinChallengeError::RateLimited)
        );
        remove_pin().unwrap();
    }
}
