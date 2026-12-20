use std::sync::mpsc::SyncSender;

use crate::{
    app::NetworkServiceStatus,
    services::cloudflare::{CloudflareRuntime, CloudflareRuntimeStatus},
};

use super::super::super::server::LocalServer;
use super::super::Update;

// The runner owns these lifecycle values; passing them explicitly keeps stop/restart state visible.
#[allow(clippy::too_many_arguments)]
pub(super) fn reconcile_cloudflare(
    network_status: &NetworkServiceStatus,
    device_uid: String,
    display_name: &str,
    server: Option<&LocalServer>,
    suspended: bool,
    network_started: &mut bool,
    runtime: &mut Option<CloudflareRuntime>,
    enabled: &mut bool,
    last_presence: &mut Option<(String, Vec<String>)>,
    presence_initialized: &mut bool,
    updates: &SyncSender<Update>,
) {
    if !*enabled {
        *enabled = true;
        match CloudflareRuntime::start(device_uid) {
            Ok(active) => {
                *runtime = Some(active);
                let _ = updates.try_send(Update::CloudflareStatus(
                    CloudflareRuntimeStatus::Authenticating,
                ));
            }
            Err(error) => {
                let _ = updates.try_send(Update::CloudflareStatus(
                    CloudflareRuntimeStatus::Failed(error.to_owned()),
                ));
                return;
            }
        }
    }

    if let Some(active) = runtime.as_ref() {
        let started = matches!(network_status, NetworkServiceStatus::Running)
            && !suspended
            && server.is_some_and(LocalServer::available);
        let candidates = if started {
            server
                .map(LocalServer::internet_candidates)
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let desired =
            (!candidates.is_empty()).then(|| (display_name.to_owned(), candidates.clone()));
        if !*presence_initialized
            || started != *network_started
            || desired.as_ref() != last_presence.as_ref()
        {
            if started {
                active.start_network(display_name.to_owned(), candidates);
            } else {
                active.stop_network_presence();
            }
            *last_presence = desired;
            *network_started = started;
            *presence_initialized = true;
        }
        while let Ok(status) = active.try_recv() {
            if should_forward_status(&status, started) {
                let _ = updates.try_send(Update::CloudflareStatus(status));
            }
        }
    }
}

fn should_forward_status(status: &CloudflareRuntimeStatus, network_started: bool) -> bool {
    match status {
        CloudflareRuntimeStatus::InboxChanged
        | CloudflareRuntimeStatus::PeerSignal { .. }
        | CloudflareRuntimeStatus::TransferCancelled(_) => network_started,
        CloudflareRuntimeStatus::PresenceChanged { online } => !online || network_started,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::{CloudflareRuntimeStatus, should_forward_status};

    #[test]
    fn stopped_network_discards_queued_inbox_events() {
        assert!(!should_forward_status(
            &CloudflareRuntimeStatus::InboxChanged,
            false
        ));
        assert!(should_forward_status(
            &CloudflareRuntimeStatus::InboxChanged,
            true
        ));
        assert!(should_forward_status(
            &CloudflareRuntimeStatus::Failed("offline".to_owned()),
            false
        ));
        assert!(!should_forward_status(
            &CloudflareRuntimeStatus::PeerSignal {
                request_id: uuid::Uuid::new_v4(),
                sender_uid: uuid::Uuid::new_v4(),
                sender_fingerprint: [1; 32],
                ice: crate::services::discovery::ice::IceDescription {
                    username_fragment: "ufrag1234".to_owned(),
                    password: "abcdefghijklmnopqrstuv".to_owned(),
                    candidates: vec!["1 1 udp 2130706431 8.8.8.8 53318 typ host".to_owned()],
                },
            },
            false
        ));
        assert!(!should_forward_status(
            &CloudflareRuntimeStatus::TransferCancelled(uuid::Uuid::new_v4()),
            false
        ));
        assert!(!should_forward_status(
            &CloudflareRuntimeStatus::PresenceChanged { online: true },
            false
        ));
        assert!(should_forward_status(
            &CloudflareRuntimeStatus::PresenceChanged { online: false },
            false
        ));
    }
}
