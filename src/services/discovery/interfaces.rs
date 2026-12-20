//! Snapshot of eligible local network interfaces for discovery and listeners.
use std::{
    io,
    net::{Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6},
};

use if_addrs::{IfAddr, Interface};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InterfaceAddress {
    pub name: String,
    pub index: u32,
    pub endpoint: SocketAddr,
    pub prefix_len: u8,
    pub broadcast: Option<Ipv4Addr>,
    pub point_to_point: bool,
}

pub(crate) fn enumerate() -> io::Result<Vec<InterfaceAddress>> {
    let mut addresses = if_addrs::get_if_addrs()?
        .into_iter()
        .filter(|interface| interface.is_oper_up() && !interface.is_loopback())
        .filter_map(address_for)
        .collect::<Vec<_>>();
    addresses.sort_by(|left, right| {
        left.endpoint
            .cmp(&right.endpoint)
            .then_with(|| left.name.cmp(&right.name))
            .then_with(|| left.index.cmp(&right.index))
    });
    addresses.dedup_by(|left, right| left.endpoint == right.endpoint && left.name == right.name);
    Ok(addresses)
}

fn address_for(interface: Interface) -> Option<InterfaceAddress> {
    let index = interface.index.unwrap_or_default();
    let name = interface.name.clone();
    let point_to_point = interface.is_p2p();
    match interface.addr {
        IfAddr::V4(address) if allowed_v4(address.ip) => Some(InterfaceAddress {
            name,
            index,
            endpoint: SocketAddr::V4(SocketAddrV4::new(address.ip, 0)),
            prefix_len: address.prefixlen,
            broadcast: (!point_to_point)
                .then_some(address.broadcast)
                .flatten()
                .filter(|broadcast| allowed_v4(*broadcast)),
            point_to_point,
        }),
        IfAddr::V6(address) if allowed_v6(address.ip) => {
            let scope = if address.ip.is_unicast_link_local() {
                if index == 0 {
                    return None;
                }
                index
            } else {
                0
            };
            Some(InterfaceAddress {
                name,
                index,
                endpoint: SocketAddr::V6(SocketAddrV6::new(address.ip, 0, 0, scope)),
                prefix_len: address.prefixlen,
                broadcast: None,
                point_to_point,
            })
        }
        _ => None,
    }
}

pub(crate) fn allowed_v4(address: Ipv4Addr) -> bool {
    !address.is_loopback()
        && !address.is_unspecified()
        && !address.is_multicast()
        && address.octets() != [255, 255, 255, 255]
        && (address.is_private() || address.is_link_local())
}

pub(crate) fn allowed_v6(address: Ipv6Addr) -> bool {
    !address.is_loopback()
        && !address.is_unspecified()
        && !address.is_multicast()
        && (address.is_unique_local() || address.is_unicast_link_local())
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, Ipv6Addr};

    use super::{allowed_v4, allowed_v6};

    #[test]
    fn address_policy_keeps_only_local_unicast_ranges() {
        assert!(allowed_v4(Ipv4Addr::new(192, 168, 1, 20)));
        assert!(allowed_v4(Ipv4Addr::new(169, 254, 2, 20)));
        assert!(!allowed_v4(Ipv4Addr::new(8, 8, 8, 8)));
        assert!(!allowed_v4(Ipv4Addr::LOCALHOST));
        assert!(allowed_v6("fd00::20".parse().unwrap()));
        assert!(allowed_v6("fe80::20".parse().unwrap()));
        assert!(!allowed_v6("2001:4860:4860::8888".parse().unwrap()));
        assert!(!allowed_v6(Ipv6Addr::LOCALHOST));
    }
}
