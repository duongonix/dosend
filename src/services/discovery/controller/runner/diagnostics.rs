//! Keep provider startup failures visible without logging peer names or addresses.
use super::super::super::{
    identity::LocalIdentity,
    mdns::MdnsProvider,
    server::{Channels, LocalServer},
    udp::UdpDiscovery,
};

pub(super) fn start_server(
    identity: &LocalIdentity,
    visible: bool,
    channels: &Channels,
) -> Option<LocalServer> {
    provider(
        "tcp_listener",
        LocalServer::start(identity, visible, channels.clone()),
    )
}

pub(super) fn start_udp(identity: &LocalIdentity) -> Option<UdpDiscovery> {
    provider("udp_discovery", UdpDiscovery::start(identity.clone()))
}

pub(super) fn recover_udp(udp: &mut Option<UdpDiscovery>, identity: &LocalIdentity) {
    if udp.is_none() {
        *udp = start_udp(identity);
    }
}

pub(super) fn recover_lan(
    identity: &LocalIdentity,
    visible: bool,
    channels: &Channels,
    server: &mut Option<LocalServer>,
    udp: &mut Option<UdpDiscovery>,
    mdns: &mut Option<MdnsProvider>,
) -> bool {
    let server_was_missing = server.is_none();
    if server_was_missing {
        *server = start_server(identity, visible, channels);
    }
    recover_udp(udp, identity);
    if mdns.is_none() || server_was_missing {
        drop(mdns.take());
        *mdns = super::native::start_mdns(identity, server.as_ref(), visible);
    }
    server_was_missing && server.is_some()
}

pub(super) fn provider<T, E: std::fmt::Display>(stage: &str, result: Result<T, E>) -> Option<T> {
    match result {
        Ok(provider) => {
            log::info!("Discovery provider ready: {stage}");
            Some(provider)
        }
        Err(error) => {
            log::warn!("Discovery provider failed: {stage}: {error}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, UdpSocket};

    #[test]
    fn udp_recovers_after_another_process_releases_the_discovery_port() {
        let identity = LocalIdentity::load_or_create("UDP recovery fixture").unwrap();
        let blocker = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 53_319)).unwrap();
        let mut udp = None;
        recover_udp(&mut udp, &identity);
        assert!(udp.is_none());
        drop(blocker);
        recover_udp(&mut udp, &identity);
        assert!(udp.is_some());
        recover_udp(&mut udp, &identity);
        assert!(udp.is_some(), "healthy provider must be retained");
    }
}
