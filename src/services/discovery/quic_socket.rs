//! Shared UDP socket for Quinn and per-transfer ICE agents.
//!
//! STUN packets are delivered to ICE subscribers; QUIC datagrams stay in Quinn's receive queue.
use std::{
    collections::VecDeque,
    future::Future,
    io::{self, IoSliceMut},
    net::SocketAddr,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll, Waker},
};

use quinn::{
    AsyncUdpSocket, UdpPoller,
    udp::{RecvMeta, Transmit},
};
use tokio::{
    net::UdpSocket,
    sync::{broadcast, watch},
};

const MAX_QUIC_QUEUE: usize = 1024;
const MAX_DATAGRAM: usize = 65_535;

#[derive(Clone, Debug)]
pub(crate) struct IceDatagram {
    pub(crate) source: SocketAddr,
    pub(crate) bytes: Vec<u8>,
}

struct Packet {
    source: SocketAddr,
    bytes: Vec<u8>,
}

struct SharedSocket {
    socket: Arc<UdpSocket>,
    local: SocketAddr,
    quic_packets: Mutex<VecDeque<Packet>>,
    quic_wakers: Mutex<Vec<Waker>>,
    ice_packets: broadcast::Sender<IceDatagram>,
}

pub(crate) struct IceUdpSocket {
    shared: Arc<SharedSocket>,
    stop: watch::Sender<bool>,
}

impl std::fmt::Debug for IceUdpSocket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IceUdpSocket")
            .field("local", &self.shared.local)
            .finish_non_exhaustive()
    }
}

impl IceUdpSocket {
    pub(crate) fn new(socket: std::net::UdpSocket) -> io::Result<Arc<Self>> {
        socket.set_nonblocking(true)?;
        let socket = Arc::new(UdpSocket::from_std(socket)?);
        let local = socket.local_addr()?;
        let (ice_packets, _) = broadcast::channel(128);
        let shared = Arc::new(SharedSocket {
            socket,
            local,
            quic_packets: Mutex::new(VecDeque::new()),
            quic_wakers: Mutex::new(Vec::new()),
            ice_packets,
        });
        let (stop, stop_rx) = watch::channel(false);
        tokio::spawn(receive_loop(shared.clone(), stop_rx));
        Ok(Arc::new(Self { shared, stop }))
    }

    pub(crate) fn local_addr(&self) -> SocketAddr {
        self.shared.local
    }

    pub(crate) fn subscribe_ice(&self) -> broadcast::Receiver<IceDatagram> {
        self.shared.ice_packets.subscribe()
    }

    pub(crate) fn send_ice(&self, packet: &[u8], target: SocketAddr) -> io::Result<()> {
        self.shared.socket.try_send_to(packet, target).map(|sent| {
            if sent != packet.len() {
                return Err(io::Error::new(
                    io::ErrorKind::WriteZero,
                    "partial UDP datagram",
                ));
            }
            Ok(())
        })?
    }
}

impl Drop for IceUdpSocket {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
    }
}

async fn receive_loop(shared: Arc<SharedSocket>, mut stop: watch::Receiver<bool>) {
    let mut buffer = vec![0_u8; MAX_DATAGRAM];
    loop {
        let received = tokio::select! {
            changed = stop.changed() => {
                if changed.is_err() || *stop.borrow() { return; }
                continue;
            }
            result = shared.socket.recv_from(&mut buffer) => result,
        };
        let Ok((length, source)) = received else {
            return;
        };
        if is_stun(&buffer[..length]) {
            let _ = shared.ice_packets.send(IceDatagram {
                source,
                bytes: buffer[..length].to_vec(),
            });
            continue;
        }
        let Ok(mut queue) = shared.quic_packets.lock() else {
            return;
        };
        if queue.len() < MAX_QUIC_QUEUE {
            queue.push_back(Packet {
                source,
                bytes: buffer[..length].to_vec(),
            });
        }
        drop(queue);
        wake_quic(&shared);
    }
}

fn is_stun(packet: &[u8]) -> bool {
    packet.len() >= 20
        && packet[0] & 0b1100_0000 == 0
        && packet.get(4..8) == Some(&[0x21, 0x12, 0xa4, 0x42])
}

fn wake_quic(shared: &SharedSocket) {
    if let Ok(mut wakers) = shared.quic_wakers.lock() {
        for waker in wakers.drain(..) {
            waker.wake();
        }
    }
}

impl AsyncUdpSocket for IceUdpSocket {
    fn create_io_poller(self: Arc<Self>) -> Pin<Box<dyn UdpPoller>> {
        let socket = self.shared.socket.clone();
        Box::pin(SocketPoller::new(socket))
    }

    fn try_send(&self, transmit: &Transmit<'_>) -> io::Result<()> {
        let segments = transmit
            .segment_size
            .filter(|size| *size > 0)
            .map(|size| transmit.contents.chunks(size).collect::<Vec<_>>())
            .unwrap_or_else(|| vec![transmit.contents]);
        for (index, packet) in segments.iter().enumerate() {
            match self.shared.socket.try_send_to(packet, transmit.destination) {
                Ok(length) if length == packet.len() => {}
                Ok(_) => {
                    return Err(io::Error::new(
                        io::ErrorKind::WriteZero,
                        "partial UDP datagram",
                    ));
                }
                Err(error) if index > 0 && error.kind() == io::ErrorKind::WouldBlock => {
                    return Ok(());
                }
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    fn poll_recv(
        &self,
        cx: &mut Context<'_>,
        bufs: &mut [IoSliceMut<'_>],
        meta: &mut [RecvMeta],
    ) -> Poll<io::Result<usize>> {
        let count = bufs.len().min(meta.len());
        let mut queue = match self.shared.quic_packets.lock() {
            Ok(queue) => queue,
            Err(_) => return Poll::Ready(Err(io::Error::other("UDP receive queue poisoned"))),
        };
        if queue.is_empty() {
            if let Ok(mut wakers) = self.shared.quic_wakers.lock()
                && !wakers.iter().any(|waker| waker.will_wake(cx.waker()))
            {
                wakers.push(cx.waker().clone());
            }
            return Poll::Pending;
        }
        let mut filled = 0;
        for index in 0..count {
            let Some(packet) = queue.pop_front() else {
                break;
            };
            let length = packet.bytes.len().min(bufs[index].len());
            bufs[index][..length].copy_from_slice(&packet.bytes[..length]);
            meta[index] = RecvMeta {
                addr: packet.source,
                len: length,
                stride: length,
                ecn: None,
                dst_ip: Some(self.shared.local.ip()),
            };
            filled += 1;
        }
        Poll::Ready(Ok(filled))
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        Ok(self.shared.local)
    }

    fn max_transmit_segments(&self) -> usize {
        1
    }
}

struct SocketPoller {
    socket: Arc<UdpSocket>,
    future: Mutex<Pin<Box<dyn Future<Output = io::Result<()>> + Send>>>,
}

impl std::fmt::Debug for SocketPoller {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SocketPoller").finish_non_exhaustive()
    }
}

impl SocketPoller {
    fn new(socket: Arc<UdpSocket>) -> Self {
        let future = writable_future(socket.clone());
        Self {
            socket,
            future: Mutex::new(future),
        }
    }
}

impl UdpPoller for SocketPoller {
    fn poll_writable(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let Ok(mut future) = this.future.lock() else {
            return Poll::Ready(Err(io::Error::other("UDP poller poisoned")));
        };
        match future.as_mut().poll(cx) {
            Poll::Ready(result) => {
                *future = writable_future(this.socket.clone());
                Poll::Ready(result)
            }
            Poll::Pending => Poll::Pending,
        }
    }
}

fn writable_future(socket: Arc<UdpSocket>) -> Pin<Box<dyn Future<Output = io::Result<()>> + Send>> {
    Box::pin(async move { socket.writable().await })
}

#[cfg(test)]
mod tests {
    use super::is_stun;

    #[test]
    fn demultiplexer_recognizes_stun_by_cookie_and_header_bits() {
        let mut packet = [0_u8; 20];
        packet[4..8].copy_from_slice(&[0x21, 0x12, 0xa4, 0x42]);
        assert!(is_stun(&packet));
        packet[0] = 0x40;
        assert!(!is_stun(&packet));
        packet[0] = 0;
        packet[4] = 0;
        assert!(!is_stun(&packet));
    }
}
