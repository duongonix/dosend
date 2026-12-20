use super::{
    super::{
        introductions::{self, Introduction},
        mdns::Candidate,
        registry::PeerRegistry,
        tls::{self, ProbeError},
    },
    Update,
};
use crate::{
    app::{ManualConnectRequest, ManualConnectStatus},
    domain::{Device, DeviceStatus},
};
use std::{
    net::{IpAddr, SocketAddr},
    sync::mpsc::{self, SyncSender},
    thread,
    time::Instant,
};

pub(super) enum ProbeJob {
    Mdns(Candidate),
    Manual {
        request: ManualConnectRequest,
        address: SocketAddr,
    },
}

pub(super) enum ProbeResult {
    Mdns {
        candidate: Candidate,
        result: Result<Device, ProbeError>,
    },
    Manual {
        request: ManualConnectRequest,
        result: Result<Device, ProbeError>,
    },
}

pub(super) fn spawn_probe(
    job: ProbeJob,
    updates: mpsc::Sender<ProbeResult>,
    introduction: Option<Introduction>,
) {
    let _ = thread::Builder::new()
        .name("dosend-peer-verifier".to_owned())
        .spawn(move || {
            let result = match job {
                ProbeJob::Mdns(candidate) => {
                    let result = super::super::probe::candidate(&candidate);
                    ProbeResult::Mdns { candidate, result }
                }
                ProbeJob::Manual { request, address } => {
                    let result = tls::probe(address, None, None);
                    ProbeResult::Manual { request, result }
                }
            };
            let verified = match &result {
                ProbeResult::Mdns {
                    result: Ok(device), ..
                }
                | ProbeResult::Manual {
                    result: Ok(device), ..
                } => Some(device.clone()),
                _ => None,
            };
            // Hold this worker's concurrency slot through the optional reverse introduction.
            if let (Some(device), Some(introduction)) = (verified, introduction) {
                introductions::send(&device, &introduction);
            }
            let _ = updates.send(result);
        });
}

pub(super) fn manual_endpoint(
    request: &ManualConnectRequest,
    local_addresses: &[IpAddr],
    own_id: uuid::Uuid,
) -> Result<SocketAddr, &'static str> {
    let _ = own_id;
    super::super::manual::validate_manual_endpoint(&request.address, request.port, local_addresses)
}

pub(super) fn apply_probe_result(
    registry: &mut PeerRegistry,
    result: ProbeResult,
    updates: &SyncSender<Update>,
    dirty: &mut bool,
) {
    let now = Instant::now();
    match result {
        ProbeResult::Mdns { candidate, result } => match result {
            Ok(device) => {
                log::info!("Discovery peer TLS verification succeeded");
                registry.verified(&candidate.fullname, device, now);
            }
            Err(error) => {
                log::warn!("Discovery peer TLS verification failed: {error:?}");
                registry.failed(
                    &candidate.fullname,
                    candidate.advertisement.id,
                    candidate.advertisement.fingerprint,
                    probe_status(&error),
                    now,
                );
            }
        },
        ProbeResult::Manual { request, result } => match result {
            Ok(device) => {
                let fingerprint = device
                    .fingerprint
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>();
                let name = device.name.clone();
                let source = format!("manual:{}:{}", request.address, request.port);
                if registry.verified_manual(source, device.clone(), now) {
                    let _ = updates.try_send(Update::ManualStatus(ManualConnectStatus::Connected(
                        format!("{name} · SHA-256 {fingerprint}"),
                    )));
                } else {
                    let _ = updates.try_send(Update::ManualStatus(ManualConnectStatus::Failed(
                        "identity_conflict".to_owned(),
                    )));
                }
            }
            Err(error) => {
                let code = match error {
                    ProbeError::Timeout => "timeout",
                    ProbeError::Incompatible => "incompatible",
                    ProbeError::IdentityMismatch | ProbeError::FingerprintMismatch => {
                        "identity_conflict"
                    }
                    ProbeError::Unreachable => "unreachable",
                    ProbeError::InvalidResponse => "invalid_response",
                };
                let _ = updates.try_send(Update::ManualStatus(ManualConnectStatus::Failed(
                    code.to_owned(),
                )));
            }
        },
    }
    *dirty = true;
}

fn probe_status(error: &ProbeError) -> DeviceStatus {
    match error {
        ProbeError::Incompatible => DeviceStatus::Incompatible,
        ProbeError::IdentityMismatch | ProbeError::FingerprintMismatch => DeviceStatus::Conflict,
        ProbeError::Timeout | ProbeError::Unreachable | ProbeError::InvalidResponse => {
            DeviceStatus::Unreachable
        }
    }
}
