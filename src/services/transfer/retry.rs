//! Bounded reconnect retries with receiver-authoritative idempotency checks.
use std::{
    collections::{HashMap, HashSet},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use crate::{
    domain::{
        Device,
        request::{Decision, RequestError, TransferRequest},
        send::SelectedItem,
    },
    services::{
        connectivity, requests,
        transfer::protocol::{
            SegmentFileStatus, SegmentStatusAck, SegmentStatusQuery, SessionStatusAck,
            SessionStatusQuery, TRANSFER_VERSION,
        },
        transport::TransportPreference,
    },
};

use super::{
    progress::ProgressWriter,
    resources::BufferPool,
    resources::WorkerPermit,
    sender::{self, PooledConnection},
};

const MAX_RETRIES: u8 = 5;
const BASE_DELAYS_MS: [u64; 5] = [500, 1_000, 2_000, 4_000, 8_000];

// These explicit collaborators keep the retry boundary's cancellation and connection ownership visible.
#[allow(clippy::too_many_arguments)]
pub(super) fn send_work_with_retry(
    device: &Device,
    request: &TransferRequest,
    sources: &[SelectedItem],
    file_ids: &[u64],
    progress: &ProgressWriter,
    buffers: &BufferPool,
    stop: &AtomicBool,
    connection: &mut Option<PooledConnection>,
    permit: &mut Option<WorkerPermit<'_>>,
    preference: Option<TransportPreference>,
) -> Result<(), RequestError> {
    let mut route_device = device.clone();
    let mut remaining = file_ids.to_vec();
    let mut segment_status = HashMap::<u64, SegmentFileStatus>::new();
    let mut failed_routes = HashSet::new();
    let mut route_failed = false;
    let mut transport_preference = preference;
    let mut last_error = RequestError::Timeout;
    for attempt in 0..=MAX_RETRIES {
        if stop.load(Ordering::Acquire) {
            return Err(RequestError::Cancelled);
        }
        if attempt > 0 {
            if route_failed {
                select_next_route(&mut route_device, &mut failed_routes);
                progress.reconnecting(&remaining);
            }
            wait_backoff(attempt, stop)?;
            match query_status(&route_device, request) {
                Ok(status) => {
                    validate_status(request, &status)?;
                    if status.decision != Decision::Accepted {
                        return Err(if status.decision == Decision::Cancelled {
                            RequestError::Cancelled
                        } else {
                            RequestError::PolicyRejected
                        });
                    }
                    for completed in &status.completed_files {
                        if !remaining.contains(&completed.file_id) {
                            continue;
                        }
                        progress.file(
                            completed.file_id,
                            completed.received_bytes,
                            0,
                            crate::domain::transfer::Status::Completed,
                        );
                    }
                    remaining.retain(|file_id| {
                        !status
                            .completed_files
                            .iter()
                            .any(|completed| completed.file_id == *file_id)
                    });
                    if remaining.is_empty() {
                        return Ok(());
                    }
                    segment_status = match query_segment_status(&route_device, request) {
                        Ok(files) => files.into_iter().map(|file| (file.file_id, file)).collect(),
                        Err(error) if retryable(error) => {
                            connection.take();
                            last_error = error;
                            route_failed = is_connectivity_error(error);
                            if route_failed {
                                failed_routes.insert(route_device.address.clone());
                            }
                            continue;
                        }
                        Err(error) => return Err(error),
                    };
                    if status
                        .active_files
                        .iter()
                        .any(|file_id| remaining.contains(file_id))
                    {
                        connection.take();
                        route_failed = false;
                        continue;
                    }
                }
                Err(error) if retryable(error) => {
                    connection.take();
                    last_error = error;
                    route_failed = is_connectivity_error(error);
                    if route_failed {
                        failed_routes.insert(route_device.address.clone());
                    }
                    continue;
                }
                Err(error) => return Err(error),
            }
        }
        if attempt > 0 {
            connection.take();
        }
        if let Err(error) = sender::ensure_connection_with_preference(
            &route_device,
            request,
            connection,
            transport_preference,
        ) {
            if retryable(error) && attempt < MAX_RETRIES {
                last_error = error;
                route_failed = is_connectivity_error(error);
                if route_failed {
                    failed_routes.insert(route_device.address.clone());
                }
                continue;
            }
            if retryable(error) {
                last_error = error;
                break;
            }
            return Err(error);
        }
        let retry_over_tcp = connection.as_ref().is_some_and(|pooled| {
            pooled.transport == crate::services::transport::TransportKind::Quic
                && pooled.preference == TransportPreference::Automatic
                && !route_device.connection_candidates.iter().any(|candidate| {
                    candidate.address == route_device.address
                        && candidate.method == crate::domain::ConnectivityMethod::Internet
                })
        });
        match sender::send_work(
            &route_device,
            request,
            sources,
            &remaining,
            progress,
            buffers,
            stop,
            connection,
            &segment_status,
            permit,
        ) {
            Ok(()) => return Ok(()),
            Err(error) if retryable(error) && attempt < MAX_RETRIES => {
                if retry_over_tcp {
                    transport_preference = Some(TransportPreference::TcpTls);
                }
                connection.take();
                last_error = error;
                route_failed = is_connectivity_error(error);
                if route_failed {
                    failed_routes.insert(route_device.address.clone());
                }
            }
            Err(error) if retryable(error) => {
                last_error = error;
                break;
            }
            Err(error) => return Err(error),
        }
    }
    Err(if is_connectivity_error(last_error) {
        RequestError::ConnectionLost
    } else {
        last_error
    })
}

fn select_next_route(device: &mut Device, failed: &mut HashSet<String>) {
    if let Some(candidate) = connectivity::next_candidate(device, failed) {
        device.address = candidate.address;
        return;
    }
    failed.clear();
    if let Some(candidate) = connectivity::next_candidate(device, failed) {
        device.address = candidate.address;
    }
}

fn is_connectivity_error(error: RequestError) -> bool {
    matches!(error, RequestError::Timeout | RequestError::Unreachable)
}

fn query_status(
    device: &Device,
    request: &TransferRequest,
) -> Result<SessionStatusAck, RequestError> {
    let query = SessionStatusQuery {
        protocol_version: TRANSFER_VERSION,
        request_id: request.request_id,
        response_token: request.response_token,
    };
    let body = serde_json::to_vec(&query).map_err(|_| RequestError::InvalidRequest)?;
    requests::client::post(device, "/v1/transfer/session/status", &body)
}

fn query_segment_status(
    device: &Device,
    request: &TransferRequest,
) -> Result<Vec<SegmentFileStatus>, RequestError> {
    let query = SegmentStatusQuery {
        protocol_version: TRANSFER_VERSION,
        request_id: request.request_id,
        response_token: request.response_token,
    };
    let body = serde_json::to_vec(&query).map_err(|_| RequestError::InvalidRequest)?;
    let status: SegmentStatusAck =
        requests::client::post(device, "/v1/transfer/session/segments/status", &body)?;
    if status.protocol_version != TRANSFER_VERSION
        || status.request_id != request.request_id
        || status.files.len() > request.items.len()
    {
        return Err(RequestError::InvalidResponse);
    }
    let mut seen = HashSet::new();
    for file in &status.files {
        let item = request
            .items
            .iter()
            .find(|item| item.id == file.file_id)
            .ok_or(RequestError::InvalidResponse)?;
        let count = file
            .file_size
            .checked_add(file.segment_size.saturating_sub(1))
            .ok_or(RequestError::InvalidResponse)?
            / file.segment_size.max(1);
        if item.kind == "directory"
            || item.size_bytes.is_some_and(|size| size != file.file_size)
            || !super::segments::validate_manifest(
                file.file_size,
                file.segment_size,
                count as usize,
            )
            || file.completed_segments.len() > count as usize
            || !seen.insert(file.file_id)
        {
            return Err(RequestError::InvalidResponse);
        }
        let mut indexes = HashSet::new();
        if file
            .completed_segments
            .iter()
            .any(|index| u64::from(*index) >= count || !indexes.insert(*index))
        {
            return Err(RequestError::InvalidResponse);
        }
    }
    Ok(status.files)
}

fn validate_status(
    request: &TransferRequest,
    status: &SessionStatusAck,
) -> Result<(), RequestError> {
    if status.protocol_version != TRANSFER_VERSION
        || status.request_id != request.request_id
        || status.completed_files.len() > request.items.len()
        || status.active_files.len() > request.items.len()
    {
        return Err(RequestError::InvalidResponse);
    }
    let mut seen = HashSet::new();
    for completed in &status.completed_files {
        let item = request
            .items
            .iter()
            .find(|item| item.id == completed.file_id)
            .ok_or(RequestError::InvalidResponse)?;
        if !completed.valid_for(
            request.request_id,
            completed.file_id,
            completed.received_bytes,
        ) || item
            .size_bytes
            .is_some_and(|size| size != completed.received_bytes)
            || !seen.insert(completed.file_id)
        {
            return Err(RequestError::InvalidResponse);
        }
    }
    for file_id in &status.active_files {
        if !request.items.iter().any(|item| item.id == *file_id) || !seen.insert(*file_id) {
            return Err(RequestError::InvalidResponse);
        }
    }
    Ok(())
}

fn retryable(error: RequestError) -> bool {
    matches!(
        error,
        RequestError::Timeout | RequestError::Unreachable | RequestError::Busy
    )
}

fn wait_backoff(attempt: u8, stop: &AtomicBool) -> Result<(), RequestError> {
    let base = BASE_DELAYS_MS[usize::from(attempt.saturating_sub(1)).min(BASE_DELAYS_MS.len() - 1)];
    let jitter = (uuid::Uuid::new_v4().as_u128() % 41) as u64;
    let delay = Duration::from_millis(base.saturating_mul(80 + jitter) / 100);
    let deadline = std::time::Instant::now() + delay;
    while std::time::Instant::now() < deadline {
        if stop.load(Ordering::Acquire) {
            return Err(RequestError::Cancelled);
        }
        std::thread::sleep(
            Duration::from_millis(50)
                .min(deadline.saturating_duration_since(std::time::Instant::now())),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_policy_excludes_security_and_integrity_errors() {
        assert!(retryable(RequestError::Timeout));
        assert!(retryable(RequestError::Unreachable));
        assert!(retryable(RequestError::Busy));
        for error in [
            RequestError::CertificateMismatch,
            RequestError::PolicyRejected,
            RequestError::Cancelled,
            RequestError::InvalidRequest,
            RequestError::IntegrityMismatch,
            RequestError::SourceChanged,
            RequestError::StorageUnavailable,
        ] {
            assert!(!retryable(error));
        }
    }

    #[test]
    fn retry_delays_are_bounded_to_five_attempts() {
        assert_eq!(BASE_DELAYS_MS, [500, 1_000, 2_000, 4_000, 8_000]);
        assert!(BASE_DELAYS_MS.iter().all(|delay| *delay <= 8_000));
    }
}
