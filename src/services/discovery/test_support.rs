use super::{identity::LocalIdentity, server::serve_connection, tls};
use crate::{
    domain::{Device, DeviceKind, DeviceStatus, TrustState},
    services::requests::{Inbox, IncomingRequest},
};
use std::{
    net::TcpListener,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

pub struct Peer {
    pub device: Device,
    pub events: flume::Receiver<IncomingRequest>,
    pub inbox: Inbox,
    #[cfg(test)]
    pub(crate) introductions: flume::Receiver<super::mdns::Candidate>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}
impl Peer {
    pub fn start() -> Self {
        let key = rcgen::KeyPair::generate().unwrap();
        let certificate = rcgen::CertificateParams::new(Vec::<String>::new())
            .unwrap()
            .self_signed(&key)
            .unwrap();
        let identity = LocalIdentity {
            id: uuid::Uuid::new_v4(),
            name: "Loopback recipient".into(),
            platform: "Windows",
            kind: DeviceKind::Desktop,
            fingerprint: tls::fingerprint(certificate.der()),
            certificate_der: certificate.der().to_vec(),
            private_key_der: key.serialize_der(),
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let device = Device {
            id: identity.id,
            name: identity.name.clone(),
            platform: "Windows".into(),
            address: address.to_string(),
            kind: identity.kind,
            available: true,
            status: DeviceStatus::Online,
            trust: TrustState::Unpaired,
            connection_candidates: vec![crate::domain::ConnectionCandidate {
                address: address.to_string(),
                method: crate::domain::ConnectivityMethod::LocalNetwork,
                verified_latency_ms: 1,
            }],
            fingerprint: identity.fingerprint,
        };
        listener.set_nonblocking(true).unwrap();
        let config = tls::server_config(&identity).unwrap();
        let info = Arc::new(Mutex::new(tls::device_info(&identity)));
        let (inbox, events) = Inbox::new();
        let (intro_tx, _introductions) = flume::bounded(8);
        let channels = super::server::Channels {
            requests: inbox.clone(),
            introductions: Some(intro_tx),
            receive_root: None,
            segments: crate::services::transfer::segments::SegmentRegistry::default(),
        };
        let stop = Arc::new(AtomicBool::new(false));
        let server_stop = stop.clone();
        let thread = thread::spawn(move || {
            while !server_stop.load(Ordering::Acquire) {
                if let Ok((stream, _)) = listener.accept() {
                    let _ =
                        serve_connection(stream, config.clone(), info.clone(), channels.clone());
                } else {
                    thread::sleep(Duration::from_millis(5));
                }
            }
        });
        Self {
            device,
            events,
            inbox,
            #[cfg(test)]
            introductions: _introductions,
            stop,
            thread: Some(thread),
        }
    }
}
impl Drop for Peer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
