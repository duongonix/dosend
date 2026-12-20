use std::{
    net::{IpAddr, Ipv6Addr, SocketAddr, SocketAddrV6},
    str::FromStr,
};

pub(crate) fn validate_manual_endpoint(
    address: &str,
    port: u16,
    local_addresses: &[IpAddr],
) -> Result<SocketAddr, &'static str> {
    if port == 0 {
        return Err("invalid_port");
    }
    let address = address.trim();
    if let Ok(ip) = IpAddr::from_str(address) {
        if local_addresses.contains(&ip) || !is_allowed_local_ip(ip, None) {
            return Err("invalid_address");
        }
        return Ok(SocketAddr::new(ip, port));
    }
    let (ip_text, scope) = address.rsplit_once('%').ok_or("invalid_address")?;
    let ip = Ipv6Addr::from_str(ip_text).map_err(|_| "invalid_address")?;
    let scope_id = scope.parse::<u32>().map_err(|_| "invalid_address")?;
    if local_addresses.contains(&IpAddr::V6(ip))
        || !is_allowed_local_ip(IpAddr::V6(ip), Some(scope_id))
    {
        return Err("invalid_address");
    }
    Ok(SocketAddr::V6(SocketAddrV6::new(ip, port, 0, scope_id)))
}

fn is_allowed_local_ip(address: IpAddr, scope_id: Option<u32>) -> bool {
    match address {
        IpAddr::V4(ip) => {
            !ip.is_loopback()
                && !ip.is_unspecified()
                && !ip.is_multicast()
                && ip.octets() != [255, 255, 255, 255]
                && (ip.is_private() || ip.is_link_local())
        }
        IpAddr::V6(ip) => {
            !ip.is_loopback()
                && !ip.is_unspecified()
                && !ip.is_multicast()
                && (ip.is_unique_local()
                    || (ip.is_unicast_link_local() && scope_id.is_some_and(|id| id > 0)))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr, SocketAddr};

    use super::{is_allowed_local_ip, validate_manual_endpoint};

    #[test]
    fn manual_addresses_are_literal_and_local_only() {
        let local = [IpAddr::V4(Ipv4Addr::new(192, 168, 1, 5))];
        assert!(validate_manual_endpoint("192.168.1.25", 53318, &local).is_ok());
        assert_eq!(
            validate_manual_endpoint("127.0.0.1", 53318, &local),
            Err("invalid_address")
        );
        assert_eq!(
            validate_manual_endpoint("8.8.8.8", 53318, &local),
            Err("invalid_address")
        );
        assert_eq!(
            validate_manual_endpoint("192.168.1.25", 0, &local),
            Err("invalid_port")
        );
        assert!(matches!(
            validate_manual_endpoint("fe80::1%3", 53318, &local),
            Ok(SocketAddr::V6(_))
        ));
        assert!(!is_allowed_local_ip(
            IpAddr::V4(Ipv4Addr::new(239, 1, 2, 3)),
            None
        ));
    }
}
