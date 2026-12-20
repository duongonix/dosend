//! Bounded RFC 5389 binding discovery on the UDP socket Quinn will keep using.
use std::{
    net::{IpAddr, SocketAddr, ToSocketAddrs, UdpSocket},
    time::Duration,
};

const MAGIC_COOKIE: u32 = 0x2112_A442;
const SERVER: &str = "stun.l.google.com:19302";
const TIMEOUT: Duration = Duration::from_millis(900);

pub(crate) fn reflexive_candidate(socket: &UdpSocket, foundation: usize) -> Option<String> {
    let local = socket.local_addr().ok()?;
    let server = SERVER
        .to_socket_addrs()
        .ok()?
        .find(|address| address.is_ipv4() == local.is_ipv4())?;
    let original_read = socket.read_timeout().ok().flatten();
    let original_write = socket.write_timeout().ok().flatten();
    let result = exchange(socket, server, local, foundation);
    let _ = socket.set_read_timeout(original_read);
    let _ = socket.set_write_timeout(original_write);
    result
}

fn exchange(
    socket: &UdpSocket,
    server: SocketAddr,
    local: SocketAddr,
    foundation: usize,
) -> Option<String> {
    socket.set_read_timeout(Some(TIMEOUT)).ok()?;
    socket.set_write_timeout(Some(TIMEOUT)).ok()?;
    let transaction = *uuid::Uuid::new_v4().as_bytes();
    let mut request = [0_u8; 20];
    request[0..2].copy_from_slice(&0x0001_u16.to_be_bytes());
    request[4..8].copy_from_slice(&MAGIC_COOKIE.to_be_bytes());
    request[8..20].copy_from_slice(&transaction[0..12]);
    socket.send_to(&request, server).ok()?;
    let mut response = [0_u8; 1024];
    let (length, from) = socket.recv_from(&mut response).ok()?;
    if from != server
        || length < 20
        || response[0..2] != 0x0101_u16.to_be_bytes()
        || response[4..8] != MAGIC_COOKIE.to_be_bytes()
        || response[8..20] != transaction[0..12]
    {
        return None;
    }
    let body_len = u16::from_be_bytes(response[2..4].try_into().ok()?) as usize;
    if body_len + 20 > length || body_len & 3 != 0 {
        return None;
    }
    let address = mapped_address(&response[20..20 + body_len], &transaction[0..12])?;
    if address.ip().is_unspecified() || address.ip().is_loopback() || address.port() == 0 {
        return None;
    }
    let priority = 1_677_729_535_u32.saturating_sub(foundation as u32);
    let candidate = format!(
        "candidate:{foundation} 1 UDP {priority} {} {} typ srflx raddr {} rport {}",
        address.ip(),
        address.port(),
        local.ip(),
        local.port()
    );
    valid_candidate_text(&candidate).then_some(candidate)
}

fn mapped_address(attributes: &[u8], transaction: &[u8]) -> Option<SocketAddr> {
    let mut offset = 0;
    while offset + 4 <= attributes.len() {
        let kind = u16::from_be_bytes(attributes[offset..offset + 2].try_into().ok()?);
        let length =
            u16::from_be_bytes(attributes[offset + 2..offset + 4].try_into().ok()?) as usize;
        let start = offset + 4;
        let end = start.checked_add(length)?;
        if end > attributes.len() {
            return None;
        }
        let value = &attributes[start..end];
        if (kind == 0x0020 || kind == 0x0001) && value.len() >= 8 {
            let family = value[1];
            let mut port = u16::from_be_bytes(value[2..4].try_into().ok()?);
            let ip = match family {
                0x01 if value.len() == 8 => {
                    let mut bytes: [u8; 4] = value[4..8].try_into().ok()?;
                    if kind == 0x0020 {
                        port ^= (MAGIC_COOKIE >> 16) as u16;
                        for (byte, mask) in bytes.iter_mut().zip(MAGIC_COOKIE.to_be_bytes()) {
                            *byte ^= mask;
                        }
                    }
                    IpAddr::from(bytes)
                }
                0x02 if value.len() == 20 => {
                    let mut bytes: [u8; 16] = value[4..20].try_into().ok()?;
                    if kind == 0x0020 {
                        port ^= (MAGIC_COOKIE >> 16) as u16;
                        let mut mask = [0_u8; 16];
                        mask[..4].copy_from_slice(&MAGIC_COOKIE.to_be_bytes());
                        mask[4..].copy_from_slice(transaction);
                        for (byte, mask) in bytes.iter_mut().zip(mask) {
                            *byte ^= mask;
                        }
                    }
                    IpAddr::from(bytes)
                }
                _ => {
                    offset = (end + 3) & !3;
                    continue;
                }
            };
            return Some(SocketAddr::new(ip, port));
        }
        offset = (end + 3) & !3;
    }
    None
}

fn valid_candidate_text(value: &str) -> bool {
    value.len() <= 1024
        && value.starts_with("candidate:")
        && !value.bytes().any(|byte| matches!(byte, b'\r' | b'\n' | 0))
}

#[cfg(test)]
mod tests {
    use super::{MAGIC_COOKIE, mapped_address};
    use std::net::{IpAddr, Ipv4Addr};

    #[test]
    fn decodes_xor_mapped_ipv4_and_rejects_truncation() {
        let transaction = [9_u8; 12];
        let address = [203, 0, 113, 17];
        let port = 45678_u16;
        let mut value = vec![0, 1];
        value.extend_from_slice(&(port ^ (MAGIC_COOKIE >> 16) as u16).to_be_bytes());
        value.extend(
            address
                .iter()
                .zip(MAGIC_COOKIE.to_be_bytes())
                .map(|(byte, mask)| byte ^ mask),
        );
        let mut attribute = vec![0, 0x20, 0, 8];
        attribute.extend(value);
        let actual = mapped_address(&attribute, &transaction).unwrap();
        assert_eq!(actual.ip(), IpAddr::V4(Ipv4Addr::from(address)));
        assert_eq!(actual.port(), port);
        assert!(mapped_address(&attribute[..6], &transaction).is_none());
    }
}
