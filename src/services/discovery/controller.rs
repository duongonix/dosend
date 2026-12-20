use std::{sync::mpsc, thread, time::Duration};

use crate::app::{AppState, ManualConnectRequest, ManualConnectStatus, NetworkServiceStatus};
use nsh_core::prelude::*;

use super::{DiscoverySnapshot, DiscoveryStatus, identity::LocalIdentity};

mod probes;
mod runner;

const UI_POLL_INTERVAL: Duration = Duration::from_millis(100);
const INITIAL_SEARCH_WINDOW: Duration = Duration::from_secs(3);
const NETWORK_POLL_INTERVAL: Duration = Duration::from_secs(5);
const AUTO_DISCOVERY_REFRESH_INTERVAL: Duration = Duration::from_secs(15);
const MAX_PROBE_WORKERS: usize = 4;
const MAX_PENDING_PROBES: usize = 128;

#[cfg(target_os = "android")]
type MulticastHold = Option<super::multicast::MulticastLock>;
#[cfg(not(target_os = "android"))]
type MulticastHold = ();

enum Command {
    Refresh,
    #[cfg(target_os = "android")]
    Suspend,
    #[cfg(target_os = "android")]
    Resume,
    Visibility(bool),
    Network(bool),
    RestartNetwork,
    Rename(String),
    Manual(ManualConnectRequest),
}

enum Update {
    Snapshot(DiscoverySnapshot),
    ManualStatus(ManualConnectStatus),
    NetworkStatus(NetworkServiceStatus),
    CloudflareStatus(crate::services::cloudflare::CloudflareRuntimeStatus),
}

pub fn install(state: AppState) {
    #[cfg(target_os = "android")]
    {
        spawn(async move {
            timer(Duration::from_millis(250)).await;
            let multicast_lock = super::multicast::MulticastLock::acquire().ok();
            start(state, multicast_lock);
        });
    }
    #[cfg(not(target_os = "android"))]
    start(state, ());
}

fn start(state: AppState, multicast_hold: MulticastHold) {
    let requested_name = state.local_device_name.get();
    let initial_visibility = state.visible_on_network.get();
    let initial_network_enabled = state.settings.get().network_enabled;
    state.network_status.set(if initial_network_enabled {
        NetworkServiceStatus::Starting
    } else {
        NetworkServiceStatus::Stopped
    });
    let identity = match LocalIdentity::load_or_create(&requested_name) {
        Ok(identity) => identity,
        Err(error) => {
            set_start_error(state, &error);
            return;
        }
    };
    super::tls::cache_local_identity(identity.clone());
    let inbox = crate::app::requests::install(state);
    let (commands_tx, commands_rx) = mpsc::sync_channel(32);
    let (updates_tx, updates_rx) = mpsc::sync_channel(8);
    if thread::Builder::new()
        .name("dosend-discovery-controller".to_owned())
        .spawn(move || {
            runner::run_controller(
                identity,
                initial_visibility,
                initial_network_enabled,
                inbox,
                multicast_hold,
                commands_rx,
                updates_tx,
            )
        })
        .is_err()
    {
        set_start_error(state, "controller_thread_failed");
        return;
    }

    spawn(async move {
        let mut last_refresh = state.discovery_refresh.get();
        let mut last_visible = state.visible_on_network.get();
        let mut last_network_enabled = state.settings.get().network_enabled;
        let mut last_restart = state.network_restart.get();
        let mut last_name = state.local_device_name.get();
        let mut last_manual_generation = 0;
        #[cfg(target_os = "android")]
        let mut last_background = lifecycle() == nsh_core::platform::Lifecycle::Background;
        loop {
            timer(UI_POLL_INTERVAL).await;

            if let Ok(snapshot) = updates_rx.try_recv() {
                apply_update(state, snapshot);
                while let Ok(snapshot) = updates_rx.try_recv() {
                    apply_update(state, snapshot);
                }
            }

            let refresh = state.discovery_refresh.get();
            if refresh != last_refresh {
                last_refresh = refresh;
                let _ = commands_tx.try_send(Command::Refresh);
            }
            let visible = state.visible_on_network.get();
            if visible != last_visible {
                last_visible = visible;
                let _ = commands_tx.try_send(Command::Visibility(visible));
            }
            let network_enabled = state.settings.get().network_enabled;
            if network_enabled != last_network_enabled {
                last_network_enabled = network_enabled;
                let _ = commands_tx.try_send(Command::Network(network_enabled));
            }
            let restart = state.network_restart.get();
            if restart != last_restart {
                last_restart = restart;
                let _ = commands_tx.try_send(Command::RestartNetwork);
            }
            let name = state.local_device_name.get();
            if name != last_name {
                last_name = name.clone();
                let _ = commands_tx.try_send(Command::Rename(name));
            }
            if let Some(request) = state.manual_connect_request.get()
                && request.generation > last_manual_generation
            {
                last_manual_generation = request.generation;
                let _ = commands_tx.try_send(Command::Manual(request));
            }
            #[cfg(target_os = "android")]
            {
                let background = lifecycle() == nsh_core::platform::Lifecycle::Background;
                if background != last_background {
                    last_background = background;
                    let command = if background {
                        Command::Suspend
                    } else {
                        Command::Resume
                    };
                    let _ = commands_tx.try_send(command);
                }
            }
        }
    });
}

fn apply_update(state: AppState, update: Update) {
    match update {
        Update::Snapshot(snapshot) => {
            state.connected_devices.update(|connected| {
                for device in connected {
                    if let Some(current) = snapshot
                        .devices
                        .iter()
                        .find(|current| current.id == device.id)
                    {
                        if current.fingerprint == device.fingerprint {
                            *device = current.clone();
                        } else {
                            device.available = false;
                            device.status = crate::domain::DeviceStatus::Conflict;
                        }
                    } else {
                        device.available = false;
                        device.status = crate::domain::DeviceStatus::Offline;
                        device.connection_candidates.clear();
                    }
                }
            });
            state.discovery.set(snapshot);
        }
        Update::ManualStatus(status) => state.manual_connect_status.set(status),
        Update::NetworkStatus(status) => {
            if !matches!(status, NetworkServiceStatus::Running) {
                state.cloudflare_presence_online.set(false);
                let cancel_p2p = state.request_attempt.with_untracked(|attempt| {
                    attempt.as_ref().is_some_and(|attempt| {
                        state.is_outgoing_p2p_signaling(attempt.request.request_id)
                    })
                });
                if cancel_p2p {
                    crate::app::requests::cancel_local(state);
                }
                state.reset_remote_signaling();
            }
            if let NetworkServiceStatus::Failed(error) = &status
                && state.network_status.get_untracked() != status
            {
                state.network_error_toast.set(Some(error.clone()));
            }
            state.network_status.set(status);
        }
        Update::CloudflareStatus(status) => {
            if let crate::services::cloudflare::CloudflareRuntimeStatus::PresenceChanged {
                online,
            } = &status
            {
                state.cloudflare_presence_online.set(*online);
                return;
            }
            if let crate::services::cloudflare::CloudflareRuntimeStatus::TransferCancelled(id) =
                &status
            {
                state.clear_remote_signaling_request(*id);
                state.record_remote_transfer_cancellation(*id);
                return;
            }
            if let crate::services::cloudflare::CloudflareRuntimeStatus::IncomingTransferRequest(
                incoming,
            ) = &status
            {
                state.queue_signaled_transfer_request(incoming.clone());
                return;
            }
            if let crate::services::cloudflare::CloudflareRuntimeStatus::TransferDecision {
                request_id,
                accepted,
                ice,
            } = &status
            {
                if !accepted {
                    crate::services::discovery::quic::clear_ice(*request_id);
                    state.record_remote_transfer_decision(*request_id, false);
                    return;
                }
                let Some(ice) = ice.clone() else {
                    state.record_remote_transfer_decision(*request_id, false);
                    return;
                };
                let state = state;
                let request_id = *request_id;
                let generation = crate::services::discovery::network_generation();
                spawn(async move {
                    let started = blocking(move || {
                        crate::services::discovery::quic::start_ice(
                            request_id, ice, true, generation,
                        )
                    })
                    .await
                    .unwrap_or(Err(std::io::Error::other("ICE worker failed")));
                    if generation != crate::services::discovery::network_generation() {
                        crate::services::discovery::quic::clear_ice(request_id);
                        return;
                    }
                    match started {
                        Ok(_) => state.record_remote_transfer_decision(request_id, true),
                        Err(error) => {
                            log::warn!("Could not start nominated ICE session: {error}");
                            crate::services::discovery::quic::clear_ice(request_id);
                            state.record_remote_transfer_decision(request_id, false);
                        }
                    }
                });
                return;
            }
            if let crate::services::cloudflare::CloudflareRuntimeStatus::PeerSignal {
                request_id,
                sender_uid,
                sender_fingerprint,
                ice,
            } = &status
            {
                state.handle_internet_transfer_signal(
                    *request_id,
                    *sender_uid,
                    *sender_fingerprint,
                    ice.clone(),
                );
                return;
            }
            if let crate::services::cloudflare::CloudflareRuntimeStatus::IceRestartOffer {
                request_id,
                restart_id,
                ice,
            } = &status
            {
                let request_id = *request_id;
                let restart_id = *restart_id;
                let ice = ice.clone();
                let generation = crate::services::discovery::network_generation();
                let _ = std::thread::Builder::new()
                    .name("dosend-ice-restart-answer".to_owned())
                    .spawn(move || {
                        let Ok(runtime) = crate::services::discovery::quic::runtime() else {
                            return;
                        };
                        let answer = crate::services::discovery::quic::apply_ice_restart(
                            request_id, ice, true,
                        );
                        if generation != crate::services::discovery::network_generation() {
                            return;
                        }
                        match answer {
                            Ok(answer) => {
                                if let Err(error) = runtime.block_on(
                                    crate::services::cloudflare::answer_ice_restart(
                                        request_id, restart_id, &answer,
                                    ),
                                ) {
                                    log::warn!("Could not relay ICE restart answer: {error}");
                                }
                            }
                            Err(error) => log::warn!("Could not apply ICE restart offer: {error}"),
                        }
                    });
                return;
            }
            if let crate::services::cloudflare::CloudflareRuntimeStatus::IceRestartAnswer {
                request_id,
                ice,
                ..
            } = &status
            {
                let request_id = *request_id;
                let ice = ice.clone();
                let generation = crate::services::discovery::network_generation();
                let _ = std::thread::Builder::new()
                    .name("dosend-ice-restart-complete".to_owned())
                    .spawn(move || {
                        if let Err(error) = crate::services::discovery::quic::apply_ice_restart(
                            request_id, ice, false,
                        ) {
                            log::warn!("Could not apply ICE restart answer: {error}");
                            return;
                        }
                        if generation != crate::services::discovery::network_generation() {
                            crate::services::discovery::quic::clear_ice(request_id);
                        }
                    });
                return;
            }
            if status == crate::services::cloudflare::CloudflareRuntimeStatus::InboxChanged {
                state.refresh_internet_friends();
                return;
            }
            if let crate::services::cloudflare::CloudflareRuntimeStatus::Registered(device_id) =
                &status
            {
                state.cloudflare_device_id.set(Some(device_id.clone()));
                let _ = super::qr::own_payload(&state.local_device_name.get_untracked());
                state.refresh_internet_friends();
            }
            state.cloudflare_status.set(status);
        }
    }
}

fn set_start_error(state: AppState, error: &str) {
    state.network_error_toast.set(Some(error.to_owned()));
    state
        .network_status
        .set(NetworkServiceStatus::Failed(error.to_owned()));
    state.discovery.update(|snapshot| {
        snapshot.status = DiscoveryStatus::Failed(error.to_owned());
    });
}
