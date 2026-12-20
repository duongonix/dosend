//! BLE advertisement and bounded GATT bootstrap protocol shared by native adapters.
use std::net::{IpAddr, SocketAddr};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::interfaces;

pub const SERVICE_UUID: Uuid = Uuid::from_u128(0x5bf0_0001_9d5b_4e9f_aa6e_83f3_2f80_0001);
pub const BOOTSTRAP_CHARACTERISTIC_UUID: Uuid =
    Uuid::from_u128(0x5bf0_0002_9d5b_4e9f_aa6e_83f3_2f80_0001);
pub const PROTOCOL_VERSION: u8 = 2;
pub const MAX_BOOTSTRAP_BYTES: usize = 4096;
pub const MAX_BOOTSTRAP_NAME_BYTES: usize = 128;
pub const MAX_ENDPOINTS: usize = 8;

const ADVERTISEMENT_VERSION: u8 = 1;
const ADVERTISEMENT_DATA_BYTES: usize = 8;
const ATT_HEADER_BYTES: usize = 6;
const ATT_WRITE_OVERHEAD_BYTES: usize = 3;
const KNOWN_CAPABILITIES: u8 = CAP_LOCAL_NETWORK | CAP_WIFI_DIRECT;

pub const CAP_LOCAL_NETWORK: u8 = 1 << 0;
pub const CAP_WIFI_DIRECT: u8 = 1 << 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Beacon {
    pub capabilities: u8,
    pub temporary_id: [u8; 6],
}

impl Beacon {
    pub fn fresh(capabilities: u8) -> Result<Self, &'static str> {
        validate_capabilities(capabilities)?;
        let id = Uuid::new_v4();
        let mut temporary_id = [0; 6];
        temporary_id.copy_from_slice(&id.as_bytes()[..6]);
        Ok(Self {
            capabilities,
            temporary_id,
        })
    }

    /// Legacy BLE payload: flags (3 bytes) + service data (26 bytes), no stable identity.
    pub fn encode_advertisement(self) -> Result<[u8; 29], &'static str> {
        validate_capabilities(self.capabilities)?;
        let mut output = [0; 29];
        output[..3].copy_from_slice(&[0x02, 0x01, 0x06]);
        output[3] = 0x19;
        output[4] = 0x21; // Service Data - 128-bit UUID.
        output[5..21].copy_from_slice(&SERVICE_UUID.to_bytes_le());
        output[21] = ADVERTISEMENT_VERSION;
        output[22] = self.capabilities;
        output[23..29].copy_from_slice(&self.temporary_id);
        Ok(output)
    }

    pub fn decode_advertisement(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() > 31 {
            return Err("advertisement_too_large");
        }
        let mut cursor = 0;
        while cursor < bytes.len() {
            let length = usize::from(bytes[cursor]);
            if length == 0 {
                break;
            }
            let end = cursor
                .checked_add(1 + length)
                .filter(|end| *end <= bytes.len())
                .ok_or("malformed_advertisement")?;
            let kind = bytes[cursor + 1];
            let data = &bytes[cursor + 2..end];
            if kind == 0x21 && data.len() >= 16 {
                let uuid_bytes: [u8; 16] = data[..16]
                    .try_into()
                    .map_err(|_| "malformed_advertisement")?;
                if Uuid::from_bytes_le(uuid_bytes) != SERVICE_UUID {
                    cursor = end;
                    continue;
                }
                if data.len() != 16 + ADVERTISEMENT_DATA_BYTES {
                    return Err("invalid_advertisement_data");
                }
                if data[16] != ADVERTISEMENT_VERSION {
                    return Err("unsupported_advertisement_version");
                }
                validate_capabilities(data[17])?;
                let mut temporary_id = [0; 6];
                temporary_id.copy_from_slice(&data[18..24]);
                return Ok(Self {
                    capabilities: data[17],
                    temporary_id,
                });
            }
            cursor = end;
        }
        Err("not_a_dosend_advertisement")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BootstrapInfo {
    pub protocol_version: u16,
    pub tcp_port: u16,
    pub device_id: Uuid,
    pub device_name: String,
    pub platform: String,
    pub certificate_fingerprint: [u8; 32],
    pub capabilities: u8,
    pub endpoints: Vec<SocketAddr>,
    pub discovery_nonce: [u8; 16],
}

impl BootstrapInfo {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.protocol_version != u16::from(PROTOCOL_VERSION)
            || self.device_id.is_nil()
            || self.tcp_port == 0
            || self.discovery_nonce.iter().all(|byte| *byte == 0)
            || self.device_name.trim().is_empty()
            || self.device_name.len() > MAX_BOOTSTRAP_NAME_BYTES
            || self.device_name.chars().any(char::is_control)
            || self.platform.trim().is_empty()
            || self.platform.len() > 32
            || self.certificate_fingerprint.iter().all(|byte| *byte == 0)
            || self.endpoints.len() > MAX_ENDPOINTS
            || self
                .endpoints
                .iter()
                .any(|endpoint| endpoint.port() == 0 || !is_local_address(endpoint.ip()))
        {
            return Err("invalid_bootstrap_info");
        }
        validate_capabilities(self.capabilities)?;
        let mut unique = std::collections::HashSet::new();
        if self
            .endpoints
            .iter()
            .any(|endpoint| !unique.insert(endpoint))
        {
            return Err("duplicate_bootstrap_endpoint");
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<Vec<u8>, &'static str> {
        self.validate()?;
        let bytes = serde_json::to_vec(self).map_err(|_| "invalid_bootstrap_info")?;
        if bytes.len() > MAX_BOOTSTRAP_BYTES {
            return Err("bootstrap_too_large");
        }
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() > MAX_BOOTSTRAP_BYTES {
            return Err("bootstrap_too_large");
        }
        let value: Self = serde_json::from_slice(bytes).map_err(|_| "invalid_bootstrap_info")?;
        value.validate()?;
        Ok(value)
    }
}

/// Frames a bootstrap message for a GATT characteristic with an MTU-aware payload size.
pub fn fragment(message_id: u16, message: &[u8], mtu: usize) -> Result<Vec<Vec<u8>>, &'static str> {
    if message.is_empty()
        || message.len() > MAX_BOOTSTRAP_BYTES
        || mtu <= ATT_HEADER_BYTES + ATT_WRITE_OVERHEAD_BYTES
    {
        return Err("invalid_gatt_fragment_request");
    }
    let payload_size = mtu - ATT_HEADER_BYTES - ATT_WRITE_OVERHEAD_BYTES;
    let count = message.len().div_ceil(payload_size);
    if count > usize::from(u16::MAX) {
        return Err("too_many_gatt_fragments");
    }
    Ok(message
        .chunks(payload_size)
        .enumerate()
        .map(|(index, part)| {
            let mut frame = Vec::with_capacity(ATT_HEADER_BYTES + part.len());
            frame.extend_from_slice(&message_id.to_be_bytes());
            frame.extend_from_slice(&(index as u16).to_be_bytes());
            frame.extend_from_slice(&(count as u16).to_be_bytes());
            frame.extend_from_slice(part);
            frame
        })
        .collect())
}

pub fn reassemble(message_id: u16, frames: &[Vec<u8>]) -> Result<Vec<u8>, &'static str> {
    if frames.is_empty() || frames.len() > usize::from(u16::MAX) {
        return Err("invalid_gatt_fragment_count");
    }
    let expected_count = frames.len() as u16;
    let mut message = Vec::new();
    for (expected_index, frame) in frames.iter().enumerate() {
        if frame.len() < ATT_HEADER_BYTES
            || u16::from_be_bytes([frame[0], frame[1]]) != message_id
            || u16::from_be_bytes([frame[2], frame[3]]) != expected_index as u16
            || u16::from_be_bytes([frame[4], frame[5]]) != expected_count
        {
            return Err("invalid_gatt_fragment");
        }
        message.extend_from_slice(&frame[ATT_HEADER_BYTES..]);
        if message.len() > MAX_BOOTSTRAP_BYTES {
            return Err("bootstrap_too_large");
        }
    }
    Ok(message)
}

fn validate_capabilities(value: u8) -> Result<(), &'static str> {
    if value == 0 || value & !KNOWN_CAPABILITIES != 0 {
        Err("invalid_ble_capabilities")
    } else {
        Ok(())
    }
}

fn is_local_address(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => interfaces::allowed_v4(address),
        IpAddr::V6(address) => interfaces::allowed_v6(address),
    }
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;

    use super::{
        Beacon, BootstrapInfo, CAP_LOCAL_NETWORK, CAP_WIFI_DIRECT, MAX_BOOTSTRAP_BYTES,
        SERVICE_UUID, fragment, reassemble,
    };

    fn bootstrap() -> BootstrapInfo {
        BootstrapInfo {
            protocol_version: 2,
            tcp_port: 53_318,
            device_id: uuid::Uuid::from_u128(1),
            device_name: "Dosend Windows".into(),
            platform: "Windows".into(),
            certificate_fingerprint: [7; 32],
            capabilities: CAP_WIFI_DIRECT | CAP_LOCAL_NETWORK,
            endpoints: vec!["192.168.49.2:53318".parse::<SocketAddr>().unwrap()],
            discovery_nonce: [9; 16],
        }
    }

    #[test]
    fn beacon_round_trips_with_only_a_rotating_id_and_flags() {
        let beacon = Beacon {
            capabilities: CAP_WIFI_DIRECT,
            temporary_id: [3, 4, 5, 6, 7, 8],
        };
        let bytes = beacon.encode_advertisement().unwrap();
        assert_eq!(bytes.len(), 29);
        assert_eq!(&bytes[5..21], &SERVICE_UUID.to_bytes_le());
        assert_eq!(Beacon::decode_advertisement(&bytes), Ok(beacon));
    }

    #[test]
    fn fresh_beacons_do_not_expose_a_persistent_identifier() {
        let first = Beacon::fresh(CAP_LOCAL_NETWORK).unwrap();
        let second = Beacon::fresh(CAP_LOCAL_NETWORK).unwrap();
        assert_ne!(first.temporary_id, second.temporary_id);
        assert_ne!(first.temporary_id, [0; 6]);
    }

    #[test]
    fn rejects_unknown_or_oversized_advertisements_and_external_routes() {
        let mut bytes = Beacon {
            capabilities: CAP_LOCAL_NETWORK,
            temporary_id: [1; 6],
        }
        .encode_advertisement()
        .unwrap();
        bytes[22] = 0x80;
        assert_eq!(
            Beacon::decode_advertisement(&bytes),
            Err("invalid_ble_capabilities")
        );
        assert_eq!(
            Beacon::decode_advertisement(&[0; 32]),
            Err("advertisement_too_large")
        );
        let mut info = bootstrap();
        info.endpoints = vec!["8.8.8.8:53318".parse().unwrap()];
        assert_eq!(info.validate(), Err("invalid_bootstrap_info"));
    }

    #[test]
    fn bootstrap_is_bounded_and_rejects_unknown_fields() {
        let encoded = bootstrap().encode().unwrap();
        assert!(encoded.len() <= MAX_BOOTSTRAP_BYTES);
        assert_eq!(BootstrapInfo::decode(&encoded), Ok(bootstrap()));
        assert_eq!(
            BootstrapInfo::decode(&vec![0; MAX_BOOTSTRAP_BYTES + 1]),
            Err("bootstrap_too_large")
        );
        assert_eq!(
            BootstrapInfo::decode(br#"{"unexpected":true}"#),
            Err("invalid_bootstrap_info")
        );
    }

    #[test]
    fn gatt_fragments_round_trip_at_legacy_mtu_and_reject_tampering() {
        let encoded = bootstrap().encode().unwrap();
        let frames = fragment(0x1234, &encoded, 23).unwrap();
        assert_eq!(reassemble(0x1234, &frames).unwrap(), encoded);
        let mut malformed = frames;
        malformed[0][2] = 0;
        malformed[0][3] = 1;
        assert_eq!(reassemble(0x1234, &malformed), Err("invalid_gatt_fragment"));
    }
}
