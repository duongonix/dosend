//! Windows Wi-Fi Direct group negotiation and secure endpoint handoff.
use std::{
    collections::{HashMap, HashSet},
    net::{IpAddr, SocketAddr},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use flume::{Receiver, Sender};
use windows::{
    Devices::{
        Enumeration::DeviceInformation,
        WiFiDirect::{
            WiFiDirectAdvertisementListenStateDiscoverability, WiFiDirectAdvertisementPublisher,
            WiFiDirectAdvertisementPublisherStatus, WiFiDirectConnectionListener,
            WiFiDirectConnectionParameters, WiFiDirectConnectionRequest,
            WiFiDirectConnectionRequestedEventArgs, WiFiDirectConnectionStatus, WiFiDirectDevice,
        },
    },
    Foundation::TypedEventHandler,
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize},
};

use super::ble::BootstrapInfo;

const PEER_QUEUE_CAPACITY: usize = 16;
const MAX_CONNECTED_PEERS: usize = 8;

enum Command {
    Connect(BootstrapInfo, bool),
    SetVisible(bool, mpsc::SyncSender<Result<(), String>>),
    Stop,
}

pub(super) struct WifiDirectRoute {
    pub bootstrap: BootstrapInfo,
    pub endpoint: SocketAddr,
}

pub(super) struct WindowsWifiDirectProvider {
    commands: mpsc::Sender<Command>,
    routes: Receiver<WifiDirectRoute>,
    worker: Option<thread::JoinHandle<()>>,
}

impl WindowsWifiDirectProvider {
    pub fn start(visible: bool) -> Result<Self, String> {
        let (routes_tx, routes) = flume::bounded(PEER_QUEUE_CAPACITY);
        let (commands, command_rx) = mpsc::channel();
        let (startup_tx, startup_rx) = mpsc::sync_channel(1);
        let startup_error = startup_tx.clone();
        let worker = thread::Builder::new()
            .name("dosend-win-wifi-direct".to_owned())
            .spawn(move || {
                if let Err(error) = radio_worker(visible, routes_tx, command_rx, startup_tx) {
                    let _ = startup_error.send(Err(error.clone()));
                    log::warn!("Windows Wi-Fi Direct stopped: {error}");
                }
            })
            .map_err(|error| format!("wifi_direct_worker:{error}"))?;
        match startup_rx.recv_timeout(Duration::from_secs(15)) {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                let _ = commands.send(Command::Stop);
                let _ = worker.join();
                return Err(error);
            }
            Err(error) => {
                let _ = commands.send(Command::Stop);
                return Err(format!("wifi_direct_startup:{error}"));
            }
        }
        Ok(Self {
            commands,
            routes,
            worker: Some(worker),
        })
    }

    pub fn connect(&self, peer: BootstrapInfo, initiate: bool) {
        let _ = self.commands.send(Command::Connect(peer, initiate));
    }

    pub fn set_visible(&self, visible: bool) -> Result<(), String> {
        let (reply, result) = mpsc::sync_channel(1);
        self.commands
            .send(Command::SetVisible(visible, reply))
            .map_err(|error| format!("wifi_direct_visibility:{error}"))?;
        result
            .recv_timeout(Duration::from_secs(5))
            .map_err(|error| format!("wifi_direct_visibility:{error}"))?
    }

    pub fn try_recv(&self) -> Result<WifiDirectRoute, flume::TryRecvError> {
        self.routes.try_recv()
    }
}

impl Drop for WindowsWifiDirectProvider {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

struct ConnectedPeer {
    device: WiFiDirectDevice,
    bootstrap: BootstrapInfo,
}

fn radio_worker(
    visible: bool,
    routes: Sender<WifiDirectRoute>,
    commands: mpsc::Receiver<Command>,
    startup: mpsc::SyncSender<Result<(), String>>,
) -> Result<(), String> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }
        .map_err(|error| format!("winrt_initialize:{error}"))?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("wifi_direct_runtime:{error}"))?;
    let (publisher, listener, request_token, requests) = start_listener(visible)?;
    let _ = startup.send(Ok(()));
    let mut peers = HashMap::<uuid::Uuid, BootstrapInfo>::new();
    let mut initiators = HashSet::<uuid::Uuid>::new();
    let mut retry_at = HashMap::<uuid::Uuid, Instant>::new();
    let mut connected = Vec::<ConnectedPeer>::new();
    let mut last_reported = HashMap::<uuid::Uuid, Instant>::new();
    loop {
        match commands.recv_timeout(Duration::from_millis(100)) {
            Ok(Command::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Ok(Command::SetVisible(visible, reply)) => {
                let _ = reply.send(set_publisher_visible(&publisher, visible));
            }
            Ok(Command::Connect(peer, initiate)) => {
                if peers.len() < PEER_QUEUE_CAPACITY {
                    if initiate {
                        initiators.insert(peer.device_id);
                    } else {
                        initiators.remove(&peer.device_id);
                    }
                    peers.insert(peer.device_id, peer);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        while let Ok(request) = requests.try_recv() {
            accept_incoming(&runtime, request, &peers, &mut connected);
        }
        for peer in peers.values() {
            if !initiators.contains(&peer.device_id)
                || connected
                    .iter()
                    .any(|connection| connection.bootstrap.device_id == peer.device_id)
                || retry_at
                    .get(&peer.device_id)
                    .is_some_and(|until| Instant::now() < *until)
            {
                continue;
            }
            retry_at.insert(peer.device_id, Instant::now() + Duration::from_secs(5));
            match connect_outgoing(&runtime, peer, peers.len()) {
                Ok(Some(device)) => {
                    connected.push(ConnectedPeer {
                        device,
                        bootstrap: peer.clone(),
                    });
                }
                Ok(None) => {}
                Err(error) => {
                    log::debug!("Wi-Fi Direct peer connection deferred: {error}");
                }
            }
            if connected.len() >= MAX_CONNECTED_PEERS {
                break;
            }
        }
        let mut index = 0;
        while index < connected.len() {
            let peer = &connected[index];
            if peer.device.ConnectionStatus().ok() != Some(WiFiDirectConnectionStatus::Connected) {
                let peer = connected.swap_remove(index);
                let _ = peer.device.Close();
                retry_at.insert(
                    peer.bootstrap.device_id,
                    Instant::now() + Duration::from_secs(5),
                );
                continue;
            }
            if last_reported
                .get(&peer.bootstrap.device_id)
                .is_none_or(|reported| reported.elapsed() >= Duration::from_secs(15))
                && let Some(endpoint) = remote_endpoint(&peer.device, peer.bootstrap.tcp_port)
            {
                let _ = routes.try_send(WifiDirectRoute {
                    bootstrap: peer.bootstrap.clone(),
                    endpoint,
                });
                last_reported.insert(peer.bootstrap.device_id, Instant::now());
            }
            index += 1;
        }
    }
    let _ = listener.RemoveConnectionRequested(request_token);
    for peer in connected {
        let _ = peer.device.Close();
    }
    let _ = publisher.Stop();
    drop(listener);
    Ok(())
}

fn start_listener(
    visible: bool,
) -> Result<
    (
        WiFiDirectAdvertisementPublisher,
        WiFiDirectConnectionListener,
        i64,
        Receiver<WiFiDirectConnectionRequest>,
    ),
    String,
> {
    let publisher = WiFiDirectAdvertisementPublisher::new()
        .map_err(|error| format!("wifi_direct_publisher:{error}"))?;
    let advertisement = publisher
        .Advertisement()
        .map_err(|error| format!("wifi_direct_advertisement:{error}"))?;
    advertisement
        .SetListenStateDiscoverability(WiFiDirectAdvertisementListenStateDiscoverability::Normal)
        .map_err(|error| format!("wifi_direct_discoverability:{error}"))?;
    advertisement
        .SetIsAutonomousGroupOwnerEnabled(false)
        .map_err(|error| format!("wifi_direct_group_owner:{error}"))?;
    let listener = WiFiDirectConnectionListener::new()
        .map_err(|error| format!("wifi_direct_listener:{error}"))?;
    let (request_tx, request_rx) = flume::bounded(PEER_QUEUE_CAPACITY);
    let handler = TypedEventHandler::<
        WiFiDirectConnectionListener,
        WiFiDirectConnectionRequestedEventArgs,
    >::new(move |_, args| {
        if let Some(args) = args.as_ref() {
            let request = args.GetConnectionRequest()?;
            let _ = request_tx.try_send(request);
        }
        Ok(())
    });
    let request_token = listener
        .ConnectionRequested(&handler)
        .map_err(|error| format!("wifi_direct_subscribe:{error}"))?;
    if visible && let Err(error) = set_publisher_visible(&publisher, true) {
        let _ = listener.RemoveConnectionRequested(request_token);
        return Err(error);
    }
    Ok((publisher, listener, request_token, request_rx))
}

fn set_publisher_visible(
    publisher: &WiFiDirectAdvertisementPublisher,
    visible: bool,
) -> Result<(), String> {
    if visible {
        publisher
            .Start()
            .map_err(|error| format!("wifi_direct_start:{error}"))?;
        if publisher.Status().ok() != Some(WiFiDirectAdvertisementPublisherStatus::Started) {
            return Err("wifi_direct_adapter_unavailable".to_owned());
        }
    } else {
        if publisher.Status().ok() == Some(WiFiDirectAdvertisementPublisherStatus::Started) {
            publisher
                .Stop()
                .map_err(|error| format!("wifi_direct_stop:{error}"))?;
        }
    }
    Ok(())
}

fn accept_incoming(
    runtime: &tokio::runtime::Runtime,
    request: WiFiDirectConnectionRequest,
    peers: &HashMap<uuid::Uuid, BootstrapInfo>,
    connected: &mut Vec<ConnectedPeer>,
) {
    let result = (|| {
        let info = request
            .DeviceInformation()
            .map_err(|error| format!("wifi_direct_request:{error}"))?;
        let id = info
            .Id()
            .map_err(|error| format!("wifi_direct_device_id:{error}"))?;
        let name = info
            .Name()
            .map_err(|error| format!("wifi_direct_device_name:{error}"))?
            .to_string();
        let Some(bootstrap) = match_bootstrap(peers, &name) else {
            return Err("wifi_direct_peer_unmatched".to_owned());
        };
        let device = connect_device(runtime, &id, true)?;
        connected.push(ConnectedPeer {
            device,
            bootstrap: bootstrap.clone(),
        });
        Ok(())
    })();
    let _ = request.Close();
    if let Err(error) = result {
        log::debug!("Wi-Fi Direct incoming request was not connected: {error}");
    }
}

fn connect_outgoing(
    runtime: &tokio::runtime::Runtime,
    peer: &BootstrapInfo,
    peer_count: usize,
) -> Result<Option<WiFiDirectDevice>, String> {
    let selector = WiFiDirectDevice::GetDeviceSelector()
        .map_err(|error| format!("wifi_direct_selector:{error}"))?;
    let devices = runtime
        .block_on(async { DeviceInformation::FindAllAsyncAqsFilter(&selector)?.await })
        .map_err(|error| format!("wifi_direct_enumerate:{error}"))?;
    let size = devices
        .Size()
        .map_err(|error| format!("wifi_direct_enumerate:{error}"))?;
    let mut choices = Vec::new();
    for index in 0..size {
        let device = devices
            .GetAt(index)
            .map_err(|error| format!("wifi_direct_enumerate:{error}"))?;
        let id = device
            .Id()
            .map_err(|error| format!("wifi_direct_device_id:{error}"))?;
        let name = device
            .Name()
            .map_err(|error| format!("wifi_direct_device_name:{error}"))?
            .to_string();
        if name.eq_ignore_ascii_case(&peer.device_name) {
            return connect_device(runtime, &id, false).map(Some);
        }
        choices.push((id, name));
    }
    if choices.len() == 1 && peer_count == 1 {
        return connect_device(runtime, &choices[0].0, false).map(Some);
    }
    Ok(None)
}

fn connect_device(
    runtime: &tokio::runtime::Runtime,
    id: &windows::core::HSTRING,
    receiver: bool,
) -> Result<WiFiDirectDevice, String> {
    let parameters = WiFiDirectConnectionParameters::new()
        .map_err(|error| format!("wifi_direct_parameters:{error}"))?;
    parameters
        .SetGroupOwnerIntent(if receiver { 15 } else { 0 })
        .map_err(|error| format!("wifi_direct_group_owner:{error}"))?;
    runtime
        .block_on(async { WiFiDirectDevice::FromIdAsync2(id, &parameters)?.await })
        .map_err(|error| format!("wifi_direct_connect:{error}"))
}

fn match_bootstrap<'a>(
    peers: &'a HashMap<uuid::Uuid, BootstrapInfo>,
    native_name: &str,
) -> Option<&'a BootstrapInfo> {
    let matching = peers
        .values()
        .filter(|peer| peer.device_name.eq_ignore_ascii_case(native_name))
        .collect::<Vec<_>>();
    if matching.len() == 1 {
        matching.first().copied()
    } else if matching.is_empty() && peers.len() == 1 {
        peers.values().next()
    } else {
        None
    }
}

fn remote_endpoint(device: &WiFiDirectDevice, port: u16) -> Option<SocketAddr> {
    let pairs = device.GetConnectionEndpointPairs().ok()?;
    for index in 0..pairs.Size().ok()? {
        let pair = pairs.GetAt(index).ok()?;
        let host = pair.RemoteHostName().ok()?.DisplayName().ok()?.to_string();
        if let Ok(address) = host.parse::<IpAddr>() {
            return Some(SocketAddr::new(address, port));
        }
    }
    None
}
