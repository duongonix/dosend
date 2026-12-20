use crate::app::NetworkServiceStatus;

use super::super::super::{DiscoveryStatus, server::LocalServer};
use super::native;

pub(super) fn initial_state(
    permission_error: Option<&str>,
    network_enabled: bool,
    server: Option<&LocalServer>,
    providers: [bool; 3],
) -> (Option<String>, NetworkServiceStatus, DiscoveryStatus) {
    let error = native::startup_error(permission_error, network_enabled, server, providers);
    let network = if !network_enabled {
        NetworkServiceStatus::Stopped
    } else if native::server_available(server) && (providers[0] || providers[1] || providers[2]) {
        NetworkServiceStatus::Running
    } else {
        NetworkServiceStatus::Failed(
            error
                .clone()
                .unwrap_or_else(|| "endpoint_unavailable".to_owned()),
        )
    };
    let discovery = if network_enabled {
        DiscoveryStatus::Searching
    } else {
        DiscoveryStatus::Degraded("network_stopped".to_owned())
    };
    (error, network, discovery)
}
