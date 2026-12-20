mod cloudflare;
mod diagnostics;
mod launch;
mod native;
mod snapshot;
mod status;
use cloudflare::reconcile_cloudflare;
use diagnostics::{start_server, start_udp};
use launch::launch_pending_probes;
use snapshot::{Iteration, finish_and_publish_snapshot};
use status::initial_state;

use std::{
    collections::VecDeque,
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use crate::app::{ManualConnectStatus, NetworkServiceStatus};

use super::super::{
    DiscoveryStatus,
    identity::LocalIdentity,
    interfaces, mdns,
    registry::PeerRegistry,
    server::{self, LocalServer},
};
use super::{
    AUTO_DISCOVERY_REFRESH_INTERVAL, Command, MAX_PENDING_PROBES, MAX_PROBE_WORKERS, MulticastHold,
    NETWORK_POLL_INTERVAL, Update,
    probes::{ProbeJob, apply_probe_result},
};
use native::{NativeDiscovery, discovery_error, server_available, start_mdns};
pub(super) fn run_controller(
    mut identity: LocalIdentity,
    initial_visibility: bool,
    mut network_enabled: bool,
    inbox: crate::services::requests::Inbox,
    #[cfg(target_os = "android")] mut multicast_hold: MulticastHold,
    #[cfg(not(target_os = "android"))] _multicast_hold: MulticastHold,
    commands: Receiver<Command>,
    updates: SyncSender<Update>,
) {
    let mut visible = initial_visibility;
    let (introductions_tx, introductions_rx) = flume::bounded(8);
    let channels = server::Channels {
        requests: inbox,
        introductions: Some(introductions_tx),
        receive_root: None,
        segments: crate::services::transfer::segments::SegmentRegistry::default(),
    };
    let mut local_network_error = network_enabled
        .then(native::request_local_network_permission)
        .flatten();
    let mut server = (network_enabled && local_network_error.is_none())
        .then(|| start_server(&identity, visible, &channels))
        .flatten();
    let mut addresses = interfaces::enumerate().unwrap_or_default();
    let mut udp = (network_enabled && local_network_error.is_none())
        .then(|| start_udp(&identity))
        .flatten();
    let mut provider = (network_enabled && local_network_error.is_none())
        .then(|| start_mdns(&identity, server.as_ref(), visible))
        .flatten();
    let mut native = NativeDiscovery::start(&identity, server.as_ref(), visible);
    let (mut startup_error, mut network_status, mut status) = initial_state(
        local_network_error,
        network_enabled,
        server.as_ref(),
        [provider.is_some(), udp.is_some(), native.is_available()],
    );
    let mut registry = PeerRegistry::default();
    let (probe_tx, probe_rx) = mpsc::channel();
    let mut pending = VecDeque::new();
    let mut active_probes = 0;
    let mut started = Instant::now();
    let mut network_checked = Instant::now();
    let mut last_discovery_refresh = Instant::now();
    let mut dirty = true;
    let _ = updates.try_send(Update::NetworkStatus(network_status.clone()));
    let mut cloudflare_runtime = None;
    let mut cloudflare_enabled = false;
    let mut cloudflare_presence = None;
    let mut cloudflare_presence_initialized = false;
    let mut cloudflare_network_started = false;
    #[cfg(target_os = "android")]
    let mut suspended = false;
    #[cfg(not(target_os = "android"))]
    let suspended = false;
    loop {
        match commands.try_recv() {
            Ok(Command::Refresh) => {
                status = DiscoveryStatus::Searching;
                started = Instant::now();
                last_discovery_refresh = Instant::now();
                if let Some(udp) = udp.as_mut() {
                    udp.refresh();
                }
                if provider
                    .as_mut()
                    .is_some_and(|provider| provider.refresh().is_err())
                {
                    provider = None;
                    startup_error = discovery_error(
                        network_enabled,
                        server_available(server.as_ref()),
                        false,
                        udp.is_some(),
                        native.is_available(),
                    );
                }
                dirty = true;
            }
            Ok(Command::Network(enabled)) => {
                if network_enabled != enabled {
                    super::super::mark_network_changed();
                    network_enabled = enabled;
                    if enabled {
                        network_status = NetworkServiceStatus::Starting;
                        let _ = updates.try_send(Update::NetworkStatus(network_status.clone()));
                        local_network_error = native::request_local_network_permission();
                        server = local_network_error
                            .is_none()
                            .then(|| start_server(&identity, visible, &channels))
                            .flatten();
                        udp = local_network_error
                            .is_none()
                            .then(|| start_udp(&identity))
                            .flatten();
                        provider = local_network_error
                            .is_none()
                            .then(|| start_mdns(&identity, server.as_ref(), visible))
                            .flatten();
                        native.restart(&identity, server.as_ref(), visible);
                        startup_error = native::startup_error(
                            local_network_error,
                            network_enabled,
                            server.as_ref(),
                            [provider.is_some(), udp.is_some(), native.is_available()],
                        );
                        network_status = if server_available(server.as_ref())
                            && (provider.is_some() || udp.is_some() || native.is_available())
                        {
                            NetworkServiceStatus::Running
                        } else {
                            NetworkServiceStatus::Failed(startup_error.clone().unwrap_or_default())
                        };
                        status = DiscoveryStatus::Searching;
                        started = Instant::now();
                    } else {
                        local_network_error = None;
                        network_status = NetworkServiceStatus::Stopping;
                        let _ = updates.try_send(Update::NetworkStatus(network_status.clone()));
                        channels.requests.cancel_all_active();
                        drop(provider.take());
                        drop(udp.take());
                        native.restart(&identity, None, false);
                        drop(server.take());
                        registry.set_offline();
                        pending.clear();
                        startup_error = Some("network_stopped".to_owned());
                        status = DiscoveryStatus::Degraded("network_stopped".to_owned());
                        network_status = NetworkServiceStatus::Stopped;
                    }
                    let _ = updates.try_send(Update::NetworkStatus(network_status.clone()));
                    dirty = true;
                }
            }
            Ok(Command::RestartNetwork) if network_enabled => {
                super::super::mark_network_changed();
                network_status = NetworkServiceStatus::Restarting;
                let _ = updates.try_send(Update::NetworkStatus(network_status.clone()));
                channels.requests.cancel_all_active();
                drop(provider.take());
                drop(udp.take());
                native.restart(&identity, None, false);
                drop(server.take());
                registry.set_offline();
                pending.clear();
                local_network_error = native::request_local_network_permission();
                server = local_network_error
                    .is_none()
                    .then(|| start_server(&identity, visible, &channels))
                    .flatten();
                udp = local_network_error
                    .is_none()
                    .then(|| start_udp(&identity))
                    .flatten();
                provider = local_network_error
                    .is_none()
                    .then(|| start_mdns(&identity, server.as_ref(), visible))
                    .flatten();
                native.restart(&identity, server.as_ref(), visible);
                startup_error = native::startup_error(
                    local_network_error,
                    network_enabled,
                    server.as_ref(),
                    [provider.is_some(), udp.is_some(), native.is_available()],
                );
                network_status = if server_available(server.as_ref())
                    && (provider.is_some() || udp.is_some() || native.is_available())
                {
                    NetworkServiceStatus::Running
                } else {
                    NetworkServiceStatus::Failed(startup_error.clone().unwrap_or_default())
                };
                status = DiscoveryStatus::Searching;
                started = Instant::now();
                last_discovery_refresh = started;
                let _ = updates.try_send(Update::NetworkStatus(network_status.clone()));
                dirty = true;
            }
            Ok(Command::RestartNetwork) => {}
            #[cfg(target_os = "android")]
            Ok(Command::Suspend) => {
                suspended = true;
                drop(provider.take());
                drop(udp.take());
                native.restart(&identity, None, false);
                pending.clear();
                #[cfg(target_os = "android")]
                {
                    drop(multicast_hold.take());
                }
                status = DiscoveryStatus::Degraded("background_suspended".to_owned());
                dirty = true;
            }
            #[cfg(target_os = "android")]
            Ok(Command::Resume) => {
                suspended = false;
                local_network_error = network_enabled
                    .then(native::request_local_network_permission)
                    .flatten();
                if local_network_error.is_some() {
                    drop(provider.take());
                    drop(udp.take());
                    drop(server.take());
                } else if network_enabled && server.is_none() {
                    server = start_server(&identity, visible, &channels);
                }
                multicast_hold = super::super::multicast::MulticastLock::acquire().ok();
                udp = (network_enabled && local_network_error.is_none())
                    .then(|| start_udp(&identity))
                    .flatten();
                provider = (network_enabled && local_network_error.is_none())
                    .then(|| start_mdns(&identity, server.as_ref(), visible))
                    .flatten();
                native.restart(&identity, server.as_ref(), visible);
                startup_error = native::startup_error(
                    local_network_error,
                    network_enabled,
                    server.as_ref(),
                    [provider.is_some(), udp.is_some(), native.is_available()],
                );
                network_status = if !network_enabled {
                    NetworkServiceStatus::Stopped
                } else if server_available(server.as_ref())
                    && (provider.is_some() || udp.is_some() || native.is_available())
                {
                    NetworkServiceStatus::Running
                } else {
                    NetworkServiceStatus::Failed(
                        startup_error
                            .clone()
                            .unwrap_or_else(|| "endpoint_unavailable".to_owned()),
                    )
                };
                let _ = updates.try_send(Update::NetworkStatus(network_status.clone()));
                status = if network_enabled {
                    DiscoveryStatus::Searching
                } else {
                    DiscoveryStatus::Degraded("network_stopped".to_owned())
                };
                started = Instant::now();
                last_discovery_refresh = Instant::now();
                dirty = true;
            }
            Ok(Command::Visibility(next_visible)) => {
                visible = next_visible;
                if let Some(server) = server.as_ref() {
                    server.set_visible(visible);
                }
                native.reconfigure(&identity, server.as_ref(), visible);
                if provider
                    .as_mut()
                    .is_some_and(|provider| provider.set_visible(visible).is_err())
                {
                    provider = None;
                    startup_error = discovery_error(
                        network_enabled,
                        server_available(server.as_ref()),
                        false,
                        udp.is_some(),
                        native.is_available(),
                    );
                }
                dirty = true;
            }
            Ok(Command::Rename(name)) => {
                if identity.set_name(&name).is_ok() {
                    if let Some(server) = server.as_ref() {
                        server.set_name(&identity);
                    }
                    native.reconfigure(&identity, server.as_ref(), visible);
                    if provider
                        .as_mut()
                        .is_some_and(|provider| provider.update_identity(identity.clone()).is_err())
                    {
                        provider = None;
                        startup_error = discovery_error(
                            network_enabled,
                            server_available(server.as_ref()),
                            false,
                            udp.is_some(),
                            native.is_available(),
                        );
                    }
                    dirty = true;
                }
            }
            Ok(Command::Manual(request)) => {
                let local_ips = addresses
                    .iter()
                    .map(|interface| interface.endpoint.ip())
                    .collect::<Vec<_>>();
                match super::probes::manual_endpoint(&request, &local_ips, identity.id) {
                    Ok(address) if pending.len() + active_probes < MAX_PENDING_PROBES => {
                        let _ =
                            updates.try_send(Update::ManualStatus(ManualConnectStatus::Connecting));
                        pending.push_back(ProbeJob::Manual { request, address });
                    }
                    Ok(_) => {
                        let _ = updates.try_send(Update::ManualStatus(
                            ManualConnectStatus::Failed("queue_full".to_owned()),
                        ));
                    }
                    Err(error) => {
                        let _ = updates.try_send(Update::ManualStatus(
                            ManualConnectStatus::Failed(error.to_owned()),
                        ));
                    }
                }
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => break,
        }

        reconcile_cloudflare(
            &network_status,
            identity.id.to_string(),
            &identity.name,
            server.as_ref(),
            suspended,
            &mut cloudflare_network_started,
            &mut cloudflare_runtime,
            &mut cloudflare_enabled,
            &mut cloudflare_presence,
            &mut cloudflare_presence_initialized,
            &updates,
        );

        let mut force_discovery_refresh = false;
        if let Some(provider) = provider.as_ref() {
            match provider.receive(Duration::from_millis(35)) {
                Ok(mdns::ServiceEvent::ServiceResolved(service)) => {
                    if let Some(candidate) = mdns::parse_resolved(&service)
                        && candidate.advertisement.id != identity.id
                    {
                        #[cfg(debug_assertions)]
                        let candidate = super::super::development::prepare(candidate);
                        if registry.observe(candidate.clone(), Instant::now())
                            && pending.len() + active_probes < MAX_PENDING_PROBES
                        {
                            pending.push_back(ProbeJob::Mdns(candidate));
                        }
                        dirty = true;
                    }
                }
                Ok(mdns::ServiceEvent::ServiceRemoved(_, fullname)) => {
                    registry.remove_service(&fullname, Instant::now());
                    dirty = true;
                }
                Ok(mdns::ServiceEvent::SearchStopped(_)) => {
                    if udp.is_none() {
                        status = DiscoveryStatus::Degraded("mdns_stopped".to_owned());
                    }
                    force_discovery_refresh = true;
                    dirty = true;
                }
                Ok(
                    mdns::ServiceEvent::SearchStarted(_) | mdns::ServiceEvent::ServiceFound(_, _),
                )
                | Ok(_)
                | Err(_) => {}
            }
        }

        if network_enabled && !suspended {
            for candidate in native.poll() {
                if candidate.advertisement.id == identity.id {
                    continue;
                }
                if registry.observe(candidate.clone(), Instant::now())
                    && pending.len() + active_probes < MAX_PENDING_PROBES
                {
                    pending.push_back(ProbeJob::Mdns(candidate));
                }
                dirty = true;
            }
        }

        let refresh_now = Instant::now();
        if !suspended
            && local_network_error.is_none()
            && (force_discovery_refresh
                || refresh_now.duration_since(last_discovery_refresh)
                    >= AUTO_DISCOVERY_REFRESH_INTERVAL)
        {
            last_discovery_refresh = refresh_now;
            if provider
                .as_mut()
                .is_none_or(|provider| provider.refresh().is_err())
            {
                provider = None;
                startup_error = discovery_error(
                    network_enabled,
                    server_available(server.as_ref()),
                    false,
                    udp.is_some(),
                    native.is_available(),
                );
                if udp.is_none() {
                    status = DiscoveryStatus::Degraded("mdns_unavailable".to_owned());
                }
                dirty = true;
            } else if force_discovery_refresh {
                status = DiscoveryStatus::Searching;
                started = refresh_now;
                startup_error = discovery_error(
                    network_enabled,
                    server_available(server.as_ref()),
                    provider.is_some(),
                    udp.is_some(),
                    native.is_available(),
                );
                dirty = true;
            }
        }

        if network_enabled
            && local_network_error.is_none()
            && (provider.is_none() || udp.is_none() || server.is_none())
            && !suspended
            && network_checked.elapsed() >= NETWORK_POLL_INTERVAL
        {
            if diagnostics::recover_lan(
                &identity,
                visible,
                &channels,
                &mut server,
                &mut udp,
                &mut provider,
            ) {
                native.refresh(&identity, server.as_ref(), visible);
            }
            startup_error = discovery_error(
                network_enabled,
                server_available(server.as_ref()),
                provider.is_some(),
                udp.is_some(),
                native.is_available(),
            );
            if provider.is_some() || native.is_available() {
                status = DiscoveryStatus::Searching;
                started = Instant::now();
            }
            dirty = true;
        }

        if network_enabled
            && !suspended
            && let Some(udp) = udp.as_mut()
        {
            for candidate in udp.poll(
                &addresses,
                server.as_ref().map(LocalServer::endpoint),
                visible,
                Instant::now(),
            ) {
                if candidate.advertisement.id != identity.id
                    && pending.len() + active_probes < MAX_PENDING_PROBES
                    && registry.observe(candidate.clone(), Instant::now())
                {
                    pending.push_back(ProbeJob::Mdns(candidate));
                }
                dirty = true;
            }
        }

        if !suspended && visible {
            for candidate in introductions_rx.try_iter().take(4) {
                #[cfg(debug_assertions)]
                let candidate = super::super::development::prepare(candidate);
                if pending.len() + active_probes < MAX_PENDING_PROBES
                    && registry.observe(candidate.clone(), Instant::now())
                {
                    pending.push_back(ProbeJob::Mdns(candidate));
                }
                dirty = true;
            }
        }
        while let Ok(result) = probe_rx.try_recv() {
            active_probes = active_probes.saturating_sub(1);
            apply_probe_result(&mut registry, result, &updates, &mut dirty);
        }
        for candidate in registry.refresh_due(Instant::now()) {
            if pending.len() + active_probes >= MAX_PENDING_PROBES {
                break;
            }
            pending.push_back(ProbeJob::Mdns(candidate));
        }
        launch_pending_probes(
            &mut pending,
            &mut active_probes,
            MAX_PROBE_WORKERS,
            suspended,
            visible,
            &identity,
            server.as_ref(),
            &probe_tx,
        );

        let now = Instant::now();
        if network_enabled
            && local_network_error.is_none()
            && !suspended
            && now.duration_since(network_checked) >= NETWORK_POLL_INTERVAL
        {
            network_checked = now;
            let next_addresses = interfaces::enumerate().unwrap_or_default();
            if next_addresses != addresses || server.is_none() {
                if next_addresses != addresses {
                    super::super::mark_network_changed();
                }
                addresses = next_addresses;
                drop(provider.take());
                if let Some(server) = server.as_mut() {
                    server.refresh_interfaces(&addresses);
                } else {
                    server = start_server(&identity, visible, &channels);
                }
                if let Some(udp) = udp.as_mut() {
                    udp.refresh();
                }
                provider = start_mdns(&identity, server.as_ref(), visible);
                native.refresh(&identity, server.as_ref(), visible);
                startup_error = discovery_error(
                    network_enabled,
                    server_available(server.as_ref()),
                    provider.is_some(),
                    udp.is_some(),
                    native.is_available(),
                );
                network_status = if server_available(server.as_ref())
                    && (provider.is_some() || udp.is_some() || native.is_available())
                {
                    NetworkServiceStatus::Running
                } else {
                    NetworkServiceStatus::Failed(startup_error.clone().unwrap_or_default())
                };
                let _ = updates.try_send(Update::NetworkStatus(network_status.clone()));
                status = if provider.is_some() || udp.is_some() || native.is_available() {
                    DiscoveryStatus::Searching
                } else {
                    DiscoveryStatus::Degraded("network_changed".to_owned())
                };
                started = now;
                dirty = true;
            }
        }
        finish_and_publish_snapshot(
            Iteration {
                status: &mut status,
                started,
                startup_error: startup_error.as_deref(),
                registry: &mut registry,
                now,
                dirty: &mut dirty,
                identity: &identity,
                server: server.as_ref(),
                visible,
            },
            &updates,
        );
        thread::sleep(Duration::from_millis(20));
    }
}
