use rcgen::{CertificateParams, DnType, KeyPair};
use ring::{
    rand::SystemRandom,
    signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as RingKeyPair},
};
#[cfg(not(test))]
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
#[cfg(test)]
use std::sync::OnceLock;
use uuid::Uuid;

#[cfg(not(test))]
const IDENTITY_KEY: &str = "dosend.device_identity.v1";
#[cfg(not(test))]
const NAME_KEY: &str = "dosend.device_name";
#[cfg(not(test))]
const PROFILE_KEY: &str = "dosend.device_profile.v1";

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(not(test), derive(Serialize, Deserialize))]
pub struct LocalDeviceProfile {
    pub uid: Uuid,
    pub name: String,
    pub platform: String,
    pub kind: crate::domain::DeviceKind,
}

#[cfg(not(test))]
#[derive(Serialize, Deserialize)]
struct StoredProfile {
    uid: Uuid,
    name: String,
    platform: String,
    kind: crate::domain::DeviceKind,
}

#[derive(Clone, Debug)]
pub struct LocalIdentity {
    pub id: Uuid,
    pub name: String,
    pub platform: &'static str,
    pub kind: crate::domain::DeviceKind,
    pub certificate_der: Vec<u8>,
    pub private_key_der: Vec<u8>,
    pub fingerprint: [u8; 32],
}

#[cfg(not(test))]
#[derive(Serialize, Deserialize)]
struct StoredIdentity {
    id: Uuid,
    certificate_hex: String,
    private_key_hex: String,
}

#[cfg(test)]
static TEST_LOCAL_IDENTITY: OnceLock<Result<LocalIdentity, String>> = OnceLock::new();
#[cfg(test)]
static TEST_LOCAL_PROFILE: OnceLock<LocalDeviceProfile> = OnceLock::new();

impl LocalDeviceProfile {
    pub fn temporary() -> Self {
        let uid = Uuid::new_v4();
        Self {
            uid,
            name: device_name_for_uid(uid),
            platform: super::current_platform().to_owned(),
            kind: local_device_kind(),
        }
    }
}

pub fn load_or_create_profile() -> Result<LocalDeviceProfile, String> {
    #[cfg(test)]
    {
        Ok(TEST_LOCAL_PROFILE
            .get_or_init(LocalDeviceProfile::temporary)
            .clone())
    }
    #[cfg(not(test))]
    {
        let stored = nsh_core::storage::Storage::get_item(PROFILE_KEY)
            .and_then(|value| serde_json::from_str::<StoredProfile>(&value).ok());
        let legacy_identity_id = nsh_core::storage::Storage::get_item(IDENTITY_KEY)
            .and_then(|value| serde_json::from_str::<StoredIdentity>(&value).ok())
            .map(|identity| identity.id);
        let uid = stored
            .as_ref()
            .map(|profile| profile.uid)
            .filter(|uid| !uid.is_nil())
            .or(legacy_identity_id.filter(|uid| !uid.is_nil()))
            .unwrap_or_else(Uuid::new_v4);
        let legacy_name =
            nsh_core::storage::Storage::get_item(NAME_KEY).filter(|name| valid_device_name(name));
        let name = stored
            .filter(|profile| valid_device_name(&profile.name))
            .map(|profile| profile.name)
            .or(legacy_name)
            .unwrap_or_else(|| device_name_for_uid(uid));
        let profile = LocalDeviceProfile {
            uid,
            name,
            platform: super::current_platform().to_owned(),
            kind: local_device_kind(),
        };
        persist_profile(&profile)?;
        Ok(profile)
    }
}

pub fn update_profile_name(name: &str) -> Result<(), String> {
    if !valid_device_name(name) {
        return Err("invalid_name".to_owned());
    }
    #[cfg(test)]
    {
        let _ = name;
        Ok(())
    }
    #[cfg(not(test))]
    {
        let mut profile = load_or_create_profile()?;
        profile.name = name.to_owned();
        persist_profile(&profile)
    }
}

#[cfg(not(test))]
fn persist_profile(profile: &LocalDeviceProfile) -> Result<(), String> {
    let stored = StoredProfile {
        uid: profile.uid,
        name: profile.name.clone(),
        platform: profile.platform.clone(),
        kind: profile.kind,
    };
    let value = serde_json::to_string(&stored).map_err(|error| error.to_string())?;
    nsh_core::storage::Storage::set_item(PROFILE_KEY, value)
        .map_err(|error| format!("device_profile_storage:{error}"))
}

impl LocalIdentity {
    pub fn signaling_public_key(&self) -> Result<Vec<u8>, &'static str> {
        let rng = SystemRandom::new();
        let pair = EcdsaKeyPair::from_pkcs8(
            &ECDSA_P256_SHA256_FIXED_SIGNING,
            &self.private_key_der,
            &rng,
        )
        .map_err(|_| "device_key_invalid")?;
        Ok(pair.public_key().as_ref().to_vec())
    }

    pub fn sign_signaling(&self, message: &[u8]) -> Result<Vec<u8>, &'static str> {
        let rng = SystemRandom::new();
        let pair = EcdsaKeyPair::from_pkcs8(
            &ECDSA_P256_SHA256_FIXED_SIGNING,
            &self.private_key_der,
            &rng,
        )
        .map_err(|_| "device_key_invalid")?;
        pair.sign(&rng, message)
            .map(|signature| signature.as_ref().to_vec())
            .map_err(|_| "device_signature_failed")
    }

    pub fn load_or_create(name: &str) -> Result<Self, String> {
        #[cfg(test)]
        {
            TEST_LOCAL_IDENTITY
                .get_or_init(|| Self::generate_ephemeral(name))
                .clone()
        }
        #[cfg(not(test))]
        {
            let _ = name;
            let profile = load_or_create_profile()?;
            let stored = nsh_core::storage::Storage::get_item(IDENTITY_KEY)
                .and_then(|value| serde_json::from_str::<StoredIdentity>(&value).ok())
                .and_then(|stored| {
                    let certificate_der = decode_hex(&stored.certificate_hex)?;
                    let private_key_der = decode_hex(&stored.private_key_hex)?;
                    (!certificate_der.is_empty() && !private_key_der.is_empty()).then_some((
                        stored.id,
                        certificate_der,
                        private_key_der,
                    ))
                })
                .filter(|(_, certificate_der, private_key_der)| {
                    super::tls::valid_key_pair(certificate_der, private_key_der)
                });

            let (id, certificate_der, private_key_der) = match stored {
                Some((id, certificate, private_key)) if id == profile.uid => {
                    (id, certificate, private_key)
                }
                Some(_) => return Err("identity:device_uid_mismatch".to_owned()),
                None => Self::generate_and_store(profile.uid)?,
            };
            let fingerprint: [u8; 32] = Sha256::digest(&certificate_der).into();
            Ok(Self {
                id,
                name: profile.name,
                platform: super::current_platform(),
                kind: local_device_kind(),
                certificate_der,
                private_key_der,
                fingerprint,
            })
        }
    }

    #[cfg(test)]
    fn generate_ephemeral(name: &str) -> Result<Self, String> {
        let key_pair = KeyPair::generate().map_err(|error| format!("key_generation:{error}"))?;
        let mut params = CertificateParams::new(Vec::<String>::new())
            .map_err(|error| format!("certificate_params:{error}"))?;
        params
            .distinguished_name
            .push(DnType::CommonName, "Dosend test identity");
        let certificate = params
            .self_signed(&key_pair)
            .map_err(|error| format!("certificate_generation:{error}"))?;
        let certificate_der = certificate.der().as_ref().to_vec();
        let private_key_der = key_pair.serialize_der();
        let fingerprint = Sha256::digest(&certificate_der).into();
        let profile = load_or_create_profile()?;
        Ok(Self {
            id: profile.uid,
            name: if valid_device_name(name) {
                name.to_owned()
            } else {
                profile.name
            },
            platform: super::current_platform(),
            kind: local_device_kind(),
            certificate_der,
            private_key_der,
            fingerprint,
        })
    }

    pub fn set_name(&mut self, name: &str) -> Result<(), String> {
        if !valid_device_name(name) {
            return Err("invalid_name".to_owned());
        }
        self.name = name.to_owned();
        Ok(())
    }

    #[cfg(not(test))]
    fn generate_and_store(id: Uuid) -> Result<(Uuid, Vec<u8>, Vec<u8>), String> {
        let key_pair = KeyPair::generate().map_err(|error| format!("key_generation:{error}"))?;
        let mut params = CertificateParams::new(Vec::<String>::new())
            .map_err(|error| format!("certificate_params:{error}"))?;
        params
            .distinguished_name
            .push(DnType::CommonName, "Dosend local identity");
        let certificate = params
            .self_signed(&key_pair)
            .map_err(|error| format!("certificate_generation:{error}"))?;
        let certificate_der = certificate.der().as_ref().to_vec();
        let private_key_der = key_pair.serialize_der();
        let stored = StoredIdentity {
            id,
            certificate_hex: encode_hex(&certificate_der),
            private_key_hex: encode_hex(&private_key_der),
        };
        let value = serde_json::to_string(&stored).map_err(|error| error.to_string())?;
        nsh_core::storage::Storage::set_item(IDENTITY_KEY, value)
            .map_err(|error| format!("storage:{error}"))?;
        Ok((id, certificate_der, private_key_der))
    }
}

pub fn default_device_name() -> String {
    device_name_for_uid(Uuid::new_v4())
}

fn device_name_for_uid(uid: Uuid) -> String {
    let suffix = uid.simple().to_string();
    format!(
        "{}-{}",
        super::current_platform(),
        suffix[..8].to_ascii_uppercase()
    )
}

pub fn valid_device_name(name: &str) -> bool {
    let count = name.chars().count();
    !name.trim().is_empty()
        && count <= 64
        && name.len() <= 240
        && !name.chars().any(char::is_control)
}

fn local_device_kind() -> crate::domain::DeviceKind {
    match super::current_platform() {
        "Android" | "iOS" => crate::domain::DeviceKind::Phone,
        "Windows" | "macOS" | "Linux" => crate::domain::DeviceKind::Desktop,
        _ => crate::domain::DeviceKind::Unknown,
    }
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    output
}

pub(super) fn decode_hex(value: &str) -> Option<Vec<u8>> {
    if !value.len().is_multiple_of(2) || value.len() > 16_384 {
        return None;
    }
    value
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let high = (pair[0] as char).to_digit(16)? as u8;
            let low = (pair[1] as char).to_digit(16)? as u8;
            Some((high << 4) | low)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{LocalIdentity, decode_hex, encode_hex, valid_device_name};
    use ring::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};

    #[test]
    fn device_names_are_bounded_and_keep_unicode() {
        assert!(valid_device_name("Điện thoại 📱"));
        assert!(!valid_device_name(""));
        assert!(!valid_device_name("bad\nname"));
        assert!(!valid_device_name(&"a".repeat(65)));
    }

    #[test]
    fn stored_der_hex_round_trips_and_rejects_malformed_data() {
        let bytes = [0, 15, 16, 255];
        assert_eq!(decode_hex(&encode_hex(&bytes)), Some(bytes.to_vec()));
        assert_eq!(decode_hex("0"), None);
        assert_eq!(decode_hex("zz"), None);
    }

    #[test]
    fn signaling_signature_uses_the_existing_device_key() {
        let identity = LocalIdentity::generate_ephemeral("signing test").unwrap();
        let public_key = identity.signaling_public_key().unwrap();
        let message = b"dosend-registration-challenge";
        let signature = identity.sign_signaling(message).unwrap();
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, public_key)
            .verify(message, &signature)
            .unwrap();
    }
}
