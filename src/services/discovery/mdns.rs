use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr, SocketAddrV6},
    time::Duration,
};

use flume::{Receiver, RecvTimeoutError};
pub(crate) use mdns_sd::ServiceEvent;
use mdns_sd::{ResolvedService, ScopedIp, ServiceDaemon, ServiceInfo};
use uuid::Uuid;

use crate::domain::DeviceKind;

use super::{identity::LocalIdentity, server::LocalEndpoint};

pub(crate) const SERVICE_TYPE: &str = "_dosend._tcp.local.";

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Advertisement {
    pub id: Uuid,
    pub name: String,
    pub platform: String,
    pub kind: DeviceKind,
    pub protocol_major: u16,
    pub fingerprint: [u8; 32],
}

#[derive(Clone, Debug)]
pub(crate) struct Candidate {
    pub fullname: String,
    pub advertisement: Advertisement,
    pub endpoints: Vec<SocketAddr>,
}

pub(crate) struct MdnsProvider {
    daemon: ServiceDaemon,
    events: Receiver<ServiceEvent>,
    identity: LocalIdentity,
    endpoint: Option<LocalEndpoint>,
    registered_name: String,
    visible: bool,
}

impl MdnsProvider {
    pub fn start(
        identity: LocalIdentity,
        endpoint: Option<LocalEndpoint>,
        visible: bool,
    ) -> Result<Self, String> {
        let daemon = ServiceDaemon::new().map_err(|error| format!("mdns_start:{error}"))?;
        let events = daemon
            .browse(SERVICE_TYPE)
            .map_err(|error| format!("mdns_browse:{error}"))?;
        let mut provider = Self {
            daemon,
            events,
            identity,
            endpoint,
            registered_name: String::new(),
            visible,
        };
        if visible {
            provider.register()?;
        }
        Ok(provider)
    }

    pub fn receive(&self, timeout: Duration) -> Result<ServiceEvent, RecvTimeoutError> {
        self.events.recv_timeout(timeout)
    }

    pub fn refresh(&mut self) -> Result<(), String> {
        let _ = self.daemon.stop_browse(SERVICE_TYPE);
        self.events = self
            .daemon
            .browse(SERVICE_TYPE)
            .map_err(|error| format!("mdns_refresh:{error}"))?;
        Ok(())
    }

    pub fn set_visible(&mut self, visible: bool) -> Result<(), String> {
        self.visible = visible;
        if visible {
            self.register()
        } else {
            self.unregister();
            Ok(())
        }
    }

    pub fn update_identity(&mut self, identity: LocalIdentity) -> Result<(), String> {
        self.unregister();
        self.identity = identity;
        if self.visible {
            self.register()
        } else {
            Ok(())
        }
    }

    fn register(&mut self) -> Result<(), String> {
        let Some(endpoint) = self.endpoint.as_ref() else {
            return Ok(());
        };
        let id = self.identity.id.simple().to_string();
        let instance = format!("dosend-{id}");
        let hostname = format!("dosend-{id}.local.");
        let properties = HashMap::from([
            ("id".to_owned(), self.identity.id.to_string()),
            ("name".to_owned(), self.identity.name.clone()),
            ("os".to_owned(), self.identity.platform.to_ascii_lowercase()),
            ("kind".to_owned(), kind_name(self.identity.kind).to_owned()),
            ("pv".to_owned(), "1.0".to_owned()),
            ("tls".to_owned(), "1".to_owned()),
            ("fp".to_owned(), encode_hex(&self.identity.fingerprint)),
        ]);
        let addresses = endpoint
            .addresses
            .iter()
            .map(SocketAddr::ip)
            .collect::<Vec<_>>();
        let info = ServiceInfo::new(
            SERVICE_TYPE,
            &instance,
            &hostname,
            addresses.as_slice(),
            endpoint.port,
            properties,
        )
        .map_err(|error| format!("mdns_service_info:{error}"))?;
        self.daemon
            .register(info)
            .map_err(|error| format!("mdns_register:{error}"))?;
        self.registered_name = format!("{instance}.{SERVICE_TYPE}");
        Ok(())
    }

    fn unregister(&mut self) {
        if !self.registered_name.is_empty() {
            let _ = self.daemon.unregister(&self.registered_name);
            self.registered_name.clear();
        }
    }
}

impl Drop for MdnsProvider {
    fn drop(&mut self) {
        self.unregister();
        if let Ok(done) = self.daemon.shutdown() {
            let _ = done.recv_timeout(Duration::from_secs(1));
        }
    }
}

pub(crate) fn parse_resolved(service: &ResolvedService) -> Option<Candidate> {
    let id = Uuid::parse_str(service.get_property_val_str("id")?).ok()?;
    let name = service.get_property_val_str("name")?.to_owned();
    if !super::identity::valid_device_name(&name) {
        return None;
    }
    let platform = normalize_platform(service.get_property_val_str("os")?)?;
    let kind = parse_kind(service.get_property_val_str("kind").unwrap_or_default());
    let protocol_major = service
        .get_property_val_str("pv")?
        .split_once('.')?
        .0
        .parse::<u16>()
        .ok()?;
    if service.get_property_val_str("tls")? != "1" || protocol_major != 1 {
        return None;
    }
    let fingerprint = decode_hex(service.get_property_val_str("fp")?)?;
    if fingerprint.len() != 32 || service.get_port() == 0 {
        return None;
    }
    let endpoints = service
        .get_addresses()
        .iter()
        .filter_map(|address| local_endpoint(address, service.get_port()))
        .take(8)
        .collect::<Vec<_>>();
    if endpoints.is_empty() {
        return None;
    }
    Some(Candidate {
        fullname: service.get_fullname().to_owned(),
        advertisement: Advertisement {
            id,
            name,
            platform,
            kind,
            protocol_major,
            fingerprint: fingerprint.try_into().ok()?,
        },
        endpoints,
    })
}

fn local_endpoint(address: &ScopedIp, port: u16) -> Option<SocketAddr> {
    match address {
        ScopedIp::V4(address) if super::interfaces::allowed_v4(*address.addr()) => {
            Some(SocketAddr::new(IpAddr::V4(*address.addr()), port))
        }
        ScopedIp::V6(address) if super::interfaces::allowed_v6(*address.addr()) => {
            let ip = *address.addr();
            let scope = if ip.is_unicast_link_local() {
                let index = address.scope_id().index;
                (index > 0).then_some(index)?
            } else {
                0
            };
            Some(SocketAddr::V6(SocketAddrV6::new(ip, port, 0, scope)))
        }
        _ => None,
    }
}

fn normalize_platform(value: &str) -> Option<String> {
    Some(match value.to_ascii_lowercase().as_str() {
        "windows" => "Windows".to_owned(),
        "android" => "Android".to_owned(),
        "macos" => "macOS".to_owned(),
        "ios" => "iOS".to_owned(),
        "linux" => "Linux".to_owned(),
        "unknown" => "Unknown".to_owned(),
        _ => return None,
    })
}

fn parse_kind(value: &str) -> DeviceKind {
    match value.to_ascii_lowercase().as_str() {
        "phone" => DeviceKind::Phone,
        "tablet" => DeviceKind::Tablet,
        "desktop" => DeviceKind::Desktop,
        "laptop" => DeviceKind::Laptop,
        _ => DeviceKind::Unknown,
    }
}

fn kind_name(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Phone => "phone",
        DeviceKind::Tablet => "tablet",
        DeviceKind::Desktop => "desktop",
        DeviceKind::Laptop => "laptop",
        DeviceKind::Unknown => "unknown",
    }
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    bytes
        .iter()
        .flat_map(|byte| {
            [
                HEX[(byte >> 4) as usize] as char,
                HEX[(byte & 0x0f) as usize] as char,
            ]
        })
        .collect()
}

fn decode_hex(value: &str) -> Option<Vec<u8>> {
    if value.len() != 64 || !value.is_ascii() {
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
    use super::decode_hex;

    #[test]
    fn fingerprint_txt_is_exactly_32_bytes() {
        assert_eq!(decode_hex(&"ab".repeat(32)).unwrap().len(), 32);
        assert!(decode_hex(&"ab".repeat(31)).is_none());
        assert!(decode_hex(&format!("{}gg", "ab".repeat(31))).is_none());
    }
}
