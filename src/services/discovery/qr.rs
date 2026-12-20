//! Stable device cards. Scanned metadata is untrusted until the peer's TLS identity is verified.
use std::io::{Cursor, Read};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use image::{ImageDecoder, ImageFormat};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::{Device, DeviceKind, DeviceStatus, TrustState};

mod export;
pub use export::save_png;

const OWN_KEY: &str = "dosend.qr.device.v1";
const CONNECTED_KEY: &str = "dosend.qr.connected.v1";
const MAX_TEXT: usize = 2048;
const MAX_IMAGE: usize = 8 * 1024 * 1024;
const MAX_CONNECTED: usize = 128;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceCard {
    app: String,
    version: u8,
    pub uid: Uuid,
    pub device_id: Option<String>,
    pub name: String,
    pub platform: String,
    pub fingerprint: String,
}

impl DeviceCard {
    fn validate(&self) -> Result<[u8; 32], &'static str> {
        if self.version != 1 {
            return Err("unsupported_version");
        }
        if self.app != "dosend"
            || self.uid.is_nil()
            || !super::identity::valid_device_name(&self.name)
            || !matches!(
                self.platform.as_str(),
                "Android" | "Windows" | "iOS" | "macOS" | "Linux"
            )
            || self.device_id.as_ref().is_some_and(|id| {
                crate::services::cloudflare::normalize_device_id(id).as_ref() != Some(id)
            })
        {
            return Err("invalid_payload");
        }
        let bytes = super::identity::decode_hex(&self.fingerprint).ok_or("invalid_payload")?;
        let fingerprint: [u8; 32] = bytes.try_into().map_err(|_| "invalid_payload")?;
        if fingerprint == [0; 32] {
            return Err("invalid_payload");
        }
        Ok(fingerprint)
    }

    pub fn encode(&self) -> Result<String, &'static str> {
        self.validate()?;
        let bytes = serde_json::to_vec(self).map_err(|_| "invalid_payload")?;
        Ok(format!(
            "dosend://device?v=1&data={}",
            URL_SAFE_NO_PAD.encode(bytes)
        ))
    }

    pub fn parse(value: &str) -> Result<Self, &'static str> {
        if value.len() > MAX_TEXT {
            return Err("invalid_payload");
        }
        let url = url::Url::parse(value).map_err(|_| "invalid_payload")?;
        if url.scheme() != "dosend"
            || url.host_str() != Some("device")
            || !matches!(url.path(), "" | "/")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
            || url.fragment().is_some()
        {
            return Err("invalid_payload");
        }
        let pairs: Vec<_> = url.query_pairs().collect();
        if pairs.len() != 2 || pairs[0].0 != "v" || pairs[1].0 != "data" {
            return Err("invalid_payload");
        }
        if pairs[0].1 != "1" {
            return Err("unsupported_version");
        }
        let bytes = URL_SAFE_NO_PAD
            .decode(pairs[1].1.as_bytes())
            .map_err(|_| "invalid_payload")?;
        let card: Self = serde_json::from_slice(&bytes).map_err(|_| "invalid_payload")?;
        card.validate()?;
        Ok(card)
    }

    pub fn device(&self) -> Result<Device, &'static str> {
        Ok(Device {
            id: self.uid,
            name: self.name.clone(),
            platform: self.platform.clone(),
            address: String::new(),
            kind: DeviceKind::from_platform(&self.platform),
            available: false,
            status: DeviceStatus::Offline,
            trust: TrustState::Unpaired,
            fingerprint: self.validate()?,
            connection_candidates: Vec::new(),
        })
    }
}

pub fn own_payload(name: &str) -> Result<String, &'static str> {
    let identity = super::tls::local_identity().map_err(|_| "identity_unavailable")?;
    let card = DeviceCard {
        app: "dosend".into(),
        version: 1,
        uid: identity.id,
        device_id: crate::services::cloudflare::cached_device_id(),
        name: name.to_owned(),
        platform: identity.platform.to_owned(),
        fingerprint: identity
            .fingerprint
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
    };
    let value = card.encode()?;
    #[cfg(not(test))]
    {
        use nsh_core::storage::Storage;
        if Storage::get_item(OWN_KEY).as_deref() != Some(&value) {
            Storage::set_item(OWN_KEY, value.clone()).map_err(|_| "qr_storage_failed")?;
        }
    }
    Ok(value)
}

pub fn connected_cards() -> Result<Vec<DeviceCard>, &'static str> {
    #[cfg(test)]
    {
        Ok(Vec::new())
    }
    #[cfg(not(test))]
    {
        let Some(value) = nsh_core::storage::Storage::get_item(CONNECTED_KEY) else {
            return Ok(Vec::new());
        };
        let cards: Vec<DeviceCard> =
            serde_json::from_str(&value).map_err(|_| "qr_storage_failed")?;
        if cards.len() > MAX_CONNECTED || cards.iter().any(|card| card.validate().is_err()) {
            return Err("qr_storage_failed");
        }
        Ok(cards)
    }
}

pub fn save_connected(card: DeviceCard) -> Result<Vec<DeviceCard>, &'static str> {
    card.validate()?;
    if Some(card.uid) == super::tls::local_identity_id().ok() {
        return Err("identity_conflict");
    }
    let mut cards = connected_cards()?;
    if let Some(previous) = cards.iter_mut().find(|previous| previous.uid == card.uid) {
        if previous.fingerprint != card.fingerprint {
            return Err("identity_conflict");
        }
        *previous = card;
    } else {
        if cards.len() >= MAX_CONNECTED {
            return Err("qr_storage_failed");
        }
        cards.push(card);
    }
    #[cfg(not(test))]
    {
        let value = serde_json::to_string(&cards).map_err(|_| "qr_storage_failed")?;
        nsh_core::storage::Storage::set_item(CONNECTED_KEY, value)
            .map_err(|_| "qr_storage_failed")?;
    }
    Ok(cards)
}

pub fn decode_image(item: &crate::domain::send::SelectedItem) -> Result<DeviceCard, &'static str> {
    let (reader, _) =
        crate::services::transfer::storage::open_source(item).map_err(|_| "image_unavailable")?;
    let mut bytes = Vec::new();
    reader
        .take((MAX_IMAGE + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "image_unavailable")?;
    if bytes.len() > MAX_IMAGE || bytes.is_empty() {
        return Err("image_too_large");
    }
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| "invalid_image")?;
    if !matches!(
        reader.format(),
        Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Bmp)
    ) {
        return Err("invalid_image");
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|_| "invalid_image")?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut image = image::DynamicImage::from_decoder(decoder).map_err(|_| "invalid_image")?;
    image.apply_orientation(orientation);
    decode_luma(image.to_luma8())
}

fn decode_luma(image: image::GrayImage) -> Result<DeviceCard, &'static str> {
    let mut prepared = rqrr::PreparedImage::prepare(image);
    let mut found = None;
    for grid in prepared.detect_grids() {
        if let Ok((_, text)) = grid.decode()
            && let Ok(card) = DeviceCard::parse(&text)
        {
            if found.as_ref().is_some_and(|previous| previous != &card) {
                return Err("qr_ambiguous");
            }
            found = Some(card);
        }
    }
    found.ok_or("qr_not_found")
}

pub fn matrix(value: &str) -> Option<Vec<Vec<bool>>> {
    if value.len() > MAX_TEXT {
        return None;
    }
    let code =
        qrcode::QrCode::with_error_correction_level(value.as_bytes(), qrcode::EcLevel::M).ok()?;
    let width = code.width();
    Some(
        code.to_colors()
            .chunks(width)
            .map(|row| row.iter().map(|c| *c == qrcode::Color::Dark).collect())
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;
    fn card() -> DeviceCard {
        DeviceCard {
            app: "dosend".into(),
            version: 1,
            uid: Uuid::new_v4(),
            device_id: Some("01AB-CDE9".into()),
            name: "Máy thử".into(),
            platform: "Windows".into(),
            fingerprint: "42".repeat(32),
        }
    }
    #[test]
    fn stable_name_sensitive_and_validated() {
        let mut card = card();
        let first = card.encode().unwrap();
        assert_eq!(DeviceCard::parse(&first).unwrap(), card);
        assert_eq!(card.encode().unwrap(), first);
        card.name = "Tên mới".into();
        assert_ne!(card.encode().unwrap(), first);
        card.fingerprint = "00".repeat(32);
        assert!(card.encode().is_err());
    }
    #[test]
    fn qr_image_round_trip() {
        let card = card();
        let matrix = matrix(&card.encode().unwrap()).unwrap();
        let side = (matrix.len() as u32 + 8) * 8;
        let mut image = image::GrayImage::from_pixel(side, side, Luma([255]));
        for (y, row) in matrix.iter().enumerate() {
            for (x, dark) in row.iter().enumerate() {
                if *dark {
                    for dy in 0..8 {
                        for dx in 0..8 {
                            image.put_pixel(
                                (x as u32 + 4) * 8 + dx,
                                (y as u32 + 4) * 8 + dy,
                                Luma([0]),
                            );
                        }
                    }
                }
            }
        }
        assert_eq!(decode_luma(image).unwrap(), card);
    }
}
