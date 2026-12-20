use super::super::super::{
    identity::LocalIdentity,
    mdns::{Advertisement, Candidate, MdnsProvider},
    server::LocalServer,
};

#[cfg(test)]
mod tests;

#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "android")]
use super::super::super::{
    android_radio::{
        AndroidRadio, request_local_network_permission as request_android_local_network_permission,
    },
    ble::{self, BootstrapInfo},
};

#[cfg(target_os = "android")]
use std::collections::HashMap;

#[cfg(target_os = "windows")]
use self::windows::{
    WindowsBleProvider, WindowsProviders, WindowsWifiDirectProvider, spawn_windows_ble_start,
    spawn_windows_start,
};
#[cfg(target_os = "windows")]
use super::super::super::ble::{self, BootstrapInfo};
#[cfg(target_os = "windows")]
use std::sync::mpsc;

pub(super) fn startup_error(
    permission_error: Option<&str>,
    network_enabled: bool,
    server: Option<&LocalServer>,
    providers: [bool; 3],
) -> Option<String> {
    permission_error.map(str::to_owned).or_else(|| {
        discovery_error(
            network_enabled,
            server_available(server),
            providers[0],
            providers[1],
            providers[2],
        )
    })
}

pub(super) fn request_local_network_permission() -> Option<&'static str> {
    #[cfg(target_os = "android")]
    {
        match request_android_local_network_permission() {
            Ok(true) => None,
            Ok(false) => Some("local_network_permission_required"),
            Err(error) => {
                log::warn!("Could not request Android local network access: {error}");
                Some("local_network_permission_error")
            }
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

pub(super) struct NativeDiscovery {
    local_id: uuid::Uuid,
    #[cfg(target_os = "windows")]
    ble: Option<WindowsBleProvider>,
    #[cfg(target_os = "windows")]
    wifi_direct: Option<WindowsWifiDirectProvider>,
    #[cfg(target_os = "windows")]
    pending_start: Option<mpsc::Receiver<WindowsProviders>>,
    #[cfg(target_os = "windows")]
    pending_start_cancel: Option<mpsc::Sender<()>>,
    #[cfg(target_os = "windows")]
    pending_ble: Option<mpsc::Receiver<Option<WindowsBleProvider>>>,
    #[cfg(target_os = "android")]
    android: Option<AndroidRadio>,
    #[cfg(target_os = "android")]
    bootstraps: HashMap<uuid::Uuid, BootstrapInfo>,
}

impl NativeDiscovery {
    fn stopped(local_id: uuid::Uuid) -> Self {
        Self {
            local_id,
            #[cfg(target_os = "windows")]
            ble: None,
            #[cfg(target_os = "windows")]
            wifi_direct: None,
            #[cfg(target_os = "windows")]
            pending_start: None,
            #[cfg(target_os = "windows")]
            pending_start_cancel: None,
            #[cfg(target_os = "windows")]
            pending_ble: None,
            #[cfg(target_os = "android")]
            android: None,
            #[cfg(target_os = "android")]
            bootstraps: HashMap::new(),
        }
    }

    pub fn start(identity: &LocalIdentity, server: Option<&LocalServer>, visible: bool) -> Self {
        if server.is_none() {
            return Self::stopped(identity.id);
        }
        #[cfg(target_os = "windows")]
        {
            let wifi_direct_enabled = crate::services::settings::load().wifi_direct_enabled;
            let (pending_start, pending_start_cancel) = spawn_windows_start(
                bootstrap_info(identity, server, false),
                visible,
                wifi_direct_enabled,
            );
            Self {
                local_id: identity.id,
                ble: None,
                wifi_direct: None,
                pending_start: Some(pending_start),
                pending_start_cancel: Some(pending_start_cancel),
                pending_ble: None,
            }
        }
        #[cfg(target_os = "android")]
        {
            let info = bootstrap_info(identity, server, true);
            let android = AndroidRadio::start(&info, visible).unwrap_or_else(|error| {
                log::warn!("Android BLE/Wi-Fi Direct unavailable: {error}");
                None
            });
            Self {
                local_id: identity.id,
                android,
                bootstraps: HashMap::new(),
            }
        }
        #[cfg(not(any(target_os = "windows", target_os = "android")))]
        {
            let _ = (identity, server, visible);
            Self {
                local_id: identity.id,
            }
        }
    }

    pub fn restart(
        &mut self,
        identity: &LocalIdentity,
        server: Option<&LocalServer>,
        visible: bool,
    ) {
        // AndroidRadio owns a Java singleton: its old Drop must run before start().
        // Passing no server is the explicit stop/suspend operation.
        drop(std::mem::replace(self, Self::stopped(identity.id)));
        if server.is_none() {
            return;
        }
        *self = Self::start(identity, server, visible);
    }

    pub fn refresh(
        &mut self,
        identity: &LocalIdentity,
        server: Option<&LocalServer>,
        visible: bool,
    ) {
        #[cfg(target_os = "windows")]
        {
            self.adopt_windows_pending();
            if self.pending_start.is_none() && self.pending_ble.is_none() {
                self.pending_ble = Some(spawn_windows_ble_start(
                    bootstrap_info(identity, server, self.wifi_direct.is_some()),
                    visible,
                ));
            }
        }
        #[cfg(target_os = "android")]
        {
            if let Some(android) = self.android.as_ref() {
                android.update_bootstrap(&bootstrap_info(identity, server, true));
            } else {
                self.android =
                    AndroidRadio::start(&bootstrap_info(identity, server, true), visible)
                        .unwrap_or_else(|error| {
                            log::warn!("Android BLE/Wi-Fi Direct unavailable: {error}");
                            None
                        });
            }
        }
        #[cfg(not(any(target_os = "windows", target_os = "android")))]
        let _ = (identity, server, visible);
        self.local_id = identity.id;
    }

    pub fn reconfigure(
        &mut self,
        identity: &LocalIdentity,
        server: Option<&LocalServer>,
        visible: bool,
    ) {
        #[cfg(target_os = "windows")]
        {
            self.adopt_windows_pending();
            if self.pending_start.is_some() {
                self.cancel_windows_start();
                *self = Self::start(identity, server, visible);
                return;
            }
            if self
                .wifi_direct
                .as_ref()
                .is_some_and(|wifi_direct| wifi_direct.set_visible(visible).is_err())
            {
                self.wifi_direct = None;
            }
            self.pending_ble = Some(spawn_windows_ble_start(
                bootstrap_info(identity, server, self.wifi_direct.is_some()),
                visible,
            ));
        }
        #[cfg(target_os = "android")]
        {
            if let Some(android) = self.android.as_ref() {
                android.update_bootstrap(&bootstrap_info(identity, server, true));
                android.set_visible(visible);
            } else {
                self.android =
                    AndroidRadio::start(&bootstrap_info(identity, server, true), visible)
                        .unwrap_or_else(|error| {
                            log::warn!("Android BLE/Wi-Fi Direct unavailable: {error}");
                            None
                        });
            }
        }
        #[cfg(not(any(target_os = "windows", target_os = "android")))]
        let _ = (identity, server, visible);
        self.local_id = identity.id;
    }

    pub fn is_available(&self) -> bool {
        #[cfg(target_os = "windows")]
        {
            self.ble.is_some() || self.wifi_direct.is_some()
        }
        #[cfg(target_os = "android")]
        {
            self.android.is_some()
        }
        #[cfg(not(any(target_os = "windows", target_os = "android")))]
        {
            false
        }
    }

    pub fn poll(&mut self) -> Vec<Candidate> {
        #[cfg(target_os = "windows")]
        {
            self.adopt_windows_pending();
            let mut candidates = Vec::new();
            if let Some(ble_provider) = self.ble.as_ref() {
                for info in std::iter::from_fn(|| ble_provider.try_recv().ok()) {
                    if info.capabilities & ble::CAP_WIFI_DIRECT != 0
                        && let Some(wifi_direct) = self.wifi_direct.as_ref()
                    {
                        wifi_direct.connect(info.clone(), self.local_id > info.device_id);
                    }
                    if let Some(candidate) = candidate_from_bootstrap(info) {
                        candidates.push(candidate);
                    }
                }
            }
            if let Some(wifi_direct) = self.wifi_direct.as_ref() {
                candidates.extend(
                    std::iter::from_fn(|| wifi_direct.try_recv().ok())
                        .filter_map(candidate_from_wifi_direct),
                );
            }
            candidates
        }
        #[cfg(target_os = "android")]
        {
            let Some(android) = self.android.as_ref() else {
                return Vec::new();
            };
            let (infos, routes) = android.poll();
            let mut candidates = Vec::new();
            for info in infos {
                let initiate = self.local_id > info.device_id;
                if info.capabilities & ble::CAP_WIFI_DIRECT != 0 {
                    android.connect(&info, initiate);
                }
                if self.bootstraps.len() < 32 || self.bootstraps.contains_key(&info.device_id) {
                    self.bootstraps.insert(info.device_id, info.clone());
                }
                if let Some(candidate) = candidate_from_bootstrap(info) {
                    candidates.push(candidate);
                }
            }
            candidates.extend(routes.into_iter().filter_map(|route| {
                self.bootstraps
                    .get(&route.device_id)
                    .cloned()
                    .and_then(|bootstrap| candidate_from_android_route(bootstrap, route.endpoint))
            }));
            return candidates;
        }
        #[cfg(not(any(target_os = "windows", target_os = "android")))]
        {
            Vec::new()
        }
    }
}

#[cfg(target_os = "windows")]
impl NativeDiscovery {
    fn cancel_windows_start(&mut self) {
        if let Some(cancel) = self.pending_start_cancel.take() {
            let _ = cancel.send(());
        }
    }

    fn adopt_windows_pending(&mut self) {
        match self
            .pending_start
            .as_ref()
            .map(|pending| pending.try_recv())
        {
            Some(Ok(providers)) => {
                self.ble = providers.ble;
                self.wifi_direct = providers.wifi_direct;
                self.pending_start = None;
                self.pending_start_cancel = None;
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => {
                self.pending_start = None;
                self.pending_start_cancel = None;
            }
            Some(Err(mpsc::TryRecvError::Empty)) | None => {}
        }
        match self.pending_ble.as_ref().map(|pending| pending.try_recv()) {
            Some(Ok(provider)) => {
                self.ble = provider;
                self.pending_ble = None;
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => self.pending_ble = None,
            Some(Err(mpsc::TryRecvError::Empty)) | None => {}
        }
    }
}

#[cfg(target_os = "windows")]
impl Drop for NativeDiscovery {
    fn drop(&mut self) {
        self.cancel_windows_start();
    }
}

pub(super) fn server_available(server: Option<&LocalServer>) -> bool {
    server.is_some_and(LocalServer::available)
}

pub(super) fn discovery_error(
    network_enabled: bool,
    server_available: bool,
    mdns_available: bool,
    udp_available: bool,
    native_available: bool,
) -> Option<String> {
    if !network_enabled {
        Some("network_stopped".to_owned())
    } else if !server_available {
        Some("endpoint_unavailable".to_owned())
    } else if !mdns_available && !udp_available && !native_available {
        Some("mdns_unavailable".to_owned())
    } else {
        None
    }
}

pub(super) fn start_mdns(
    identity: &LocalIdentity,
    server: Option<&LocalServer>,
    visible: bool,
) -> Option<MdnsProvider> {
    super::diagnostics::provider(
        "mdns",
        MdnsProvider::start(
            identity.clone(),
            server.map(|server| server.endpoint().clone()),
            visible,
        ),
    )
}

#[cfg(any(target_os = "android", target_os = "windows"))]
fn bootstrap_info(
    identity: &LocalIdentity,
    server: Option<&LocalServer>,
    wifi_direct: bool,
) -> BootstrapInfo {
    let mut endpoints = server
        .filter(|server| server.available())
        .map(|server| server.endpoint().addresses.clone())
        .unwrap_or_default();
    endpoints.truncate(1);
    let mut discovery_nonce = [0; 16];
    discovery_nonce.copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    BootstrapInfo {
        protocol_version: u16::from(ble::PROTOCOL_VERSION),
        tcp_port: server.map_or(53_318, |server| server.endpoint().port),
        device_id: identity.id,
        device_name: identity.name.clone(),
        platform: identity.platform.to_owned(),
        certificate_fingerprint: identity.fingerprint,
        capabilities: (if wifi_direct { ble::CAP_WIFI_DIRECT } else { 0 })
            | if endpoints.is_empty() {
                0
            } else {
                ble::CAP_LOCAL_NETWORK
            },
        endpoints,
        discovery_nonce,
    }
}

#[cfg(any(target_os = "android", target_os = "windows"))]
fn candidate_from_bootstrap(info: BootstrapInfo) -> Option<Candidate> {
    info.validate().ok()?;
    Some(Candidate {
        fullname: format!("ble:{}", info.device_id),
        advertisement: Advertisement {
            id: info.device_id,
            name: info.device_name,
            platform: info.platform.clone(),
            kind: device_kind(&info.platform),
            protocol_major: 1,
            fingerprint: info.certificate_fingerprint,
        },
        endpoints: info.endpoints,
    })
}

#[cfg(target_os = "windows")]
fn candidate_from_wifi_direct(
    route: super::super::super::windows_wifi_direct::WifiDirectRoute,
) -> Option<Candidate> {
    route.bootstrap.validate().ok()?;
    if route.endpoint.port() == 0 || !allowed_endpoint(route.endpoint.ip()) {
        return None;
    }
    if route.bootstrap.capabilities & super::super::super::ble::CAP_WIFI_DIRECT == 0 {
        return None;
    }
    Some(Candidate {
        fullname: format!("wifi-direct:{}", route.bootstrap.device_id),
        advertisement: Advertisement {
            id: route.bootstrap.device_id,
            name: route.bootstrap.device_name,
            platform: route.bootstrap.platform.clone(),
            kind: device_kind(&route.bootstrap.platform),
            protocol_major: 1,
            fingerprint: route.bootstrap.certificate_fingerprint,
        },
        endpoints: vec![route.endpoint],
    })
}

#[cfg(target_os = "android")]
fn candidate_from_android_route(
    info: BootstrapInfo,
    endpoint: std::net::SocketAddr,
) -> Option<Candidate> {
    info.validate().ok()?;
    if endpoint.port() == 0 || !allowed_endpoint(endpoint.ip()) {
        return None;
    }
    if info.capabilities & ble::CAP_WIFI_DIRECT == 0 {
        return None;
    }
    Some(Candidate {
        fullname: format!("wifi-direct:{}", info.device_id),
        advertisement: Advertisement {
            id: info.device_id,
            name: info.device_name,
            platform: info.platform.clone(),
            kind: device_kind(&info.platform),
            protocol_major: 1,
            fingerprint: info.certificate_fingerprint,
        },
        endpoints: vec![endpoint],
    })
}

#[cfg(any(target_os = "windows", target_os = "android"))]
fn device_kind(platform: &str) -> crate::domain::DeviceKind {
    match platform.to_ascii_lowercase().as_str() {
        "android" | "ios" => crate::domain::DeviceKind::Phone,
        "windows" | "macos" | "linux" => crate::domain::DeviceKind::Desktop,
        _ => crate::domain::DeviceKind::Unknown,
    }
}

#[cfg(any(target_os = "windows", target_os = "android"))]
fn allowed_endpoint(address: std::net::IpAddr) -> bool {
    match address {
        std::net::IpAddr::V4(address) => super::super::super::interfaces::allowed_v4(address),
        std::net::IpAddr::V6(address) => super::super::super::interfaces::allowed_v6(address),
    }
}
