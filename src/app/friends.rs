use uuid::Uuid;

use super::AppState;

const REMOTE_DECISION_TTL_MS: u64 = 90_000;
const MAX_REMOTE_DECISIONS: usize = 128;

impl AppState {
    pub fn local_p2p_device(&self) -> Option<crate::domain::Device> {
        let id = self.send_draft.with(|draft| draft.selected_device)?;
        let device = self.discovery.with(|snapshot| {
            snapshot
                .devices
                .iter()
                .find(|device| {
                    device.id == id
                        && device.available
                        && device.fingerprint != [0; 32]
                        && device.address.parse::<std::net::SocketAddr>().is_ok()
                })
                .cloned()
        })?;
        let matches_friend = self.internet_friends.with(|friends| {
            friends
                .iter()
                .filter(|friend| friend.id == id)
                .all(|friend| friend.fingerprint == device.fingerprint)
        });
        matches_friend.then_some(device)
    }

    pub fn refresh_internet_friends(&self) {
        let state = *self;
        nsh_core::element::spawn(async move {
            let friends = crate::services::cloudflare::list_friends().await;
            let requests = crate::services::cloudflare::list_incoming_requests().await;
            match friends {
                Ok(friends) => {
                    let mut devices = Vec::new();
                    let mut device_ids = std::collections::HashMap::new();
                    for friend in friends {
                        let uid = friend.device_uid;
                        device_ids.insert(uid, friend.device_id.clone());
                        if let Some(device) = to_device(friend) {
                            devices.push(device);
                        }
                    }
                    state.internet_friends.set(devices);
                    state.friend_device_ids.set(device_ids);
                }
                Err(error) => state.network_error_toast.set(Some(error)),
            }
            match requests {
                Ok(requests) => {
                    state.friend_requests.set(requests);
                }
                Err(error) => state.network_error_toast.set(Some(error)),
            }
        });
    }

    pub fn request_internet_friend(&self) {
        let id = self.friend_device_id_draft.get_untracked();
        self.request_internet_friend_id(id);
    }

    pub fn request_internet_friend_id(&self, value: String) {
        if self.friend_action_busy.get_untracked() {
            return;
        }
        let Some(device_id) = crate::services::cloudflare::normalize_device_id(&value) else {
            self.friend_action_message
                .set(Some("invalid_device_id".to_owned()));
            return;
        };
        self.friend_action_busy.set(true);
        self.friend_action_message.set(None);
        let state = *self;
        nsh_core::element::spawn(async move {
            let result = crate::services::cloudflare::request_friend(device_id).await;
            state.friend_action_busy.set(false);
            match result {
                Ok(()) => {
                    state.friend_device_id_draft.set(String::new());
                    state
                        .friend_action_message
                        .set(Some("friend_request_sent".to_owned()));
                    state.refresh_internet_friends();
                }
                Err(error) if is_pending_friend_request_error(&error) => {
                    state.refresh_internet_friends();
                    state
                        .friend_action_message
                        .set(Some("incoming_request_pending".to_owned()));
                }
                Err(error) => state.friend_action_message.set(Some(error)),
            }
        });
    }

    pub fn decide_internet_friend_request(&self, request_id: Uuid, accepted: bool) {
        if self.friend_action_request.get_untracked().is_some() {
            return;
        }
        let generation = self
            .friend_action_generation
            .get_untracked()
            .wrapping_add(1);
        self.friend_action_generation.set(generation);
        self.friend_action_request.set(Some((request_id, accepted)));
        self.friend_action_started_at_ms
            .set(Some(crate::services::requests::now_ms()));
        self.friend_request_result_toast.set(None);
        let state = *self;
        nsh_core::element::spawn(async move {
            let result = crate::services::cloudflare::decide_request(request_id, accepted).await;
            if state.friend_action_generation.get_untracked() != generation {
                return;
            }
            state.friend_action_started_at_ms.set(None);
            state.friend_action_request.set(None);
            match result {
                Ok(()) => {
                    state
                        .friend_requests
                        .update(|requests| requests.retain(|request| request.id != request_id));
                    state.friend_request_result_toast.set(Some(
                        if accepted {
                            "friend_request_accepted"
                        } else {
                            "friend_request_declined"
                        }
                        .to_owned(),
                    ));
                    state.refresh_internet_friends();
                }
                Err(error) if error.ends_with("_timeout") => state
                    .friend_request_result_toast
                    .set(Some("friend_request_timeout".to_owned())),
                Err(error) => state.network_error_toast.set(Some(error)),
            }
        });
    }

    pub fn remove_internet_friend(&self, device_uid: Uuid) {
        if self.friend_action_busy.get_untracked() {
            return;
        }
        self.friend_action_busy.set(true);
        let state = *self;
        nsh_core::element::spawn(async move {
            let result = crate::services::cloudflare::remove_friend(device_uid).await;
            state.friend_action_busy.set(false);
            match result {
                Ok(()) => {
                    state
                        .internet_friends
                        .update(|friends| friends.retain(|friend| friend.id != device_uid));
                    state.friend_device_ids.update(|ids| {
                        ids.remove(&device_uid);
                    });
                    if matches!(
                        state.dialog.get_untracked(),
                        Some(super::DialogKind::DeviceDetails(id, _)) if id == device_uid
                    ) {
                        state.dialog.set(None);
                    }
                    state
                        .friend_request_result_toast
                        .set(Some("friend_removed".to_owned()));
                    state.refresh_internet_friends();
                }
                Err(error) => state.network_error_toast.set(Some(error)),
            }
        });
    }

    pub fn block_internet_device(&self, device_uid: Uuid) {
        let state = *self;
        nsh_core::element::spawn(async move {
            match crate::services::cloudflare::block_device(device_uid, true).await {
                Ok(()) => {
                    state
                        .friend_request_result_toast
                        .set(Some("friend_blocked".to_owned()));
                    state.refresh_internet_friends();
                }
                Err(error) => state.network_error_toast.set(Some(error)),
            }
        });
    }

    pub fn handle_internet_transfer_signal(
        &self,
        request_id: Uuid,
        _sender_uid: Uuid,
        _fingerprint: [u8; 32],
        ice: crate::services::discovery::ice::IceDescription,
    ) {
        let generation = crate::services::discovery::network_generation();
        if let Err(error) =
            crate::services::discovery::quic::store_remote_ice_offer(request_id, ice, generation)
        {
            log::warn!("Incoming Internet ICE offer rejected: {error}");
            return;
        }
        self.remote_signaling_requests.update(|requests| {
            if !requests.contains(&request_id) {
                requests.push(request_id);
                if requests.len() > 128 {
                    requests.remove(0);
                }
            }
        });
        if let Some(accepted) = self.take_pending_remote_decision(request_id) {
            self.clear_remote_signaling_request(request_id);
            send_remote_decision(request_id, accepted);
        }
    }

    pub fn is_remote_signaling_request(&self, request_id: Uuid) -> bool {
        self.remote_signaling_requests
            .with_untracked(|requests| requests.contains(&request_id))
    }

    pub fn clear_remote_signaling_request(&self, request_id: Uuid) {
        self.remote_signaling_requests
            .update(|requests| requests.retain(|id| *id != request_id));
    }

    pub fn remember_remote_decision(&self, request_id: Uuid, accepted: bool) {
        let now = crate::services::requests::now_ms();
        self.pending_remote_decisions.update(|decisions| {
            remember_decision(decisions, request_id, accepted, now);
        });
    }

    pub(crate) fn flush_pending_remote_decision(&self, request_id: Uuid) {
        if let Some(accepted) = self.take_pending_remote_decision(request_id) {
            self.clear_remote_signaling_request(request_id);
            send_remote_decision(request_id, accepted);
        }
    }

    fn take_pending_remote_decision(&self, request_id: Uuid) -> Option<bool> {
        let mut result = None;
        let now = crate::services::requests::now_ms();
        self.pending_remote_decisions.update(|decisions| {
            result = take_decision(decisions, request_id, now);
        });
        result
    }

    pub fn reset_remote_signaling(&self) {
        self.remote_signaling_requests.set(Vec::new());
        self.remote_transfer_request_commands.set(Vec::new());
        self.remote_transfer_decisions.set(Vec::new());
        self.pending_remote_decisions.set(Vec::new());
        self.pending_remote_cancellations.set(Vec::new());
        let outgoing = self.outgoing_p2p_signaling.get_untracked();
        self.outgoing_p2p_signaling.set(Vec::new());
        if !outgoing.is_empty() {
            self.p2p_cleanup_ready.set(false);
        }
        for request_id in outgoing {
            send_remote_cancel(*self, request_id);
        }
    }

    pub fn track_outgoing_p2p_signaling(&self, request_id: Uuid) {
        self.outgoing_p2p_signaling.update(|requests| {
            if !requests.contains(&request_id) {
                requests.push(request_id);
                if requests.len() > 128 {
                    requests.remove(0);
                }
            }
        });
    }

    pub fn is_outgoing_p2p_signaling(&self, request_id: Uuid) -> bool {
        self.outgoing_p2p_signaling
            .with_untracked(|requests| requests.contains(&request_id))
    }

    pub fn clear_outgoing_p2p_signaling(&self, request_id: Uuid) {
        self.outgoing_p2p_signaling
            .update(|requests| requests.retain(|id| *id != request_id));
    }

    pub fn cancel_outgoing_p2p_signaling(&self, request_id: Uuid) {
        let tracked = self.is_outgoing_p2p_signaling(request_id);
        self.clear_outgoing_p2p_signaling(request_id);
        if tracked {
            self.p2p_cleanup_ready.set(false);
            send_remote_cancel(*self, request_id);
        }
    }

    pub fn record_remote_transfer_cancellation(&self, request_id: Uuid) {
        let expires_at = crate::services::requests::now_ms().saturating_add(90_000);
        self.pending_remote_cancellations.update(|pending| {
            pending.retain(|(_, expiry)| *expiry > crate::services::requests::now_ms());
            if !pending.iter().any(|(id, _)| *id == request_id) {
                pending.push((request_id, expires_at));
                if pending.len() > 128 {
                    pending.remove(0);
                }
            }
        });
        self.response_command.set(Some((
            request_id,
            crate::domain::request::Decision::Cancelled,
        )));
    }

    pub fn consume_remote_transfer_cancellation(&self, request_id: Uuid) -> bool {
        let now = crate::services::requests::now_ms();
        let mut consumed = false;
        self.pending_remote_cancellations.update(|pending| {
            pending.retain(|(_, expiry)| *expiry > now);
            if let Some(index) = pending.iter().position(|(id, _)| *id == request_id) {
                pending.remove(index);
                consumed = true;
            }
        });
        consumed
    }

    pub fn clear_remote_transfer_cancellation(&self, request_id: Uuid) {
        self.pending_remote_cancellations
            .update(|pending| pending.retain(|(id, _)| *id != request_id));
    }
}

fn send_remote_decision(request_id: Uuid, accepted: bool) {
    nsh_core::element::spawn(async move {
        if let Err(error) =
            crate::services::cloudflare::decide_transfer_request(request_id, accepted).await
        {
            log::warn!("Internet transfer decision signal failed: {error}");
        }
    });
}

fn send_remote_cancel(state: AppState, request_id: Uuid) {
    nsh_core::element::spawn(async move {
        if let Err(error) = crate::services::cloudflare::cancel_transfer_request(request_id).await {
            log::debug!("Internet transfer cancellation signal ended: {error}");
        }
        state
            .p2p_cleanup_ready
            .set(!crate::services::cloudflare::has_pending_transfer_cleanup());
    });
}

fn remember_decision(
    decisions: &mut Vec<(Uuid, bool, u64)>,
    request_id: Uuid,
    accepted: bool,
    now: u64,
) {
    decisions.retain(|(_, _, expires_at)| *expires_at > now);
    if let Some(decision) = decisions.iter_mut().find(|(id, _, _)| *id == request_id) {
        *decision = (
            request_id,
            accepted,
            now.saturating_add(REMOTE_DECISION_TTL_MS),
        );
        return;
    }
    if decisions.len() >= MAX_REMOTE_DECISIONS {
        decisions.remove(0);
    }
    decisions.push((
        request_id,
        accepted,
        now.saturating_add(REMOTE_DECISION_TTL_MS),
    ));
}

fn take_decision(
    decisions: &mut Vec<(Uuid, bool, u64)>,
    request_id: Uuid,
    now: u64,
) -> Option<bool> {
    decisions.retain(|(_, _, expires_at)| *expires_at > now);
    let index = decisions.iter().position(|(id, _, _)| *id == request_id)?;
    Some(decisions.remove(index).1)
}

fn is_pending_friend_request_error(error: &str) -> bool {
    matches!(
        error,
        "incoming_request_pending" | "incoming_request_coming"
    )
}

fn to_device(friend: crate::services::cloudflare::FriendDevice) -> Option<crate::domain::Device> {
    decode_hash(&friend.key_hash)?;
    let fingerprint = decode_hash(&friend.certificate_fingerprint)?;
    let connection_candidates = friend
        .candidates
        .iter()
        .filter_map(|candidate| parse_server_reflexive_candidate(candidate))
        .collect::<Vec<_>>();
    let address = connection_candidates
        .first()
        .map(|candidate| candidate.address.clone())
        .unwrap_or_default();
    let available = friend.online && !connection_candidates.is_empty();
    Some(crate::domain::Device {
        id: friend.device_uid,
        name: if friend.display_name.trim().is_empty() {
            "Dosend device".to_owned()
        } else {
            friend.display_name
        },
        kind: crate::domain::DeviceKind::from_platform(&friend.platform),
        platform: friend.platform,
        address,
        available,
        status: if available {
            crate::domain::DeviceStatus::Online
        } else {
            crate::domain::DeviceStatus::Offline
        },
        // The reciprocal friend record carries the key-bound TLS fingerprint; transfer approval
        // and PIN policy remain enforced by the existing receive path.
        trust: crate::domain::TrustState::Trusted,
        fingerprint,
        connection_candidates,
    })
}

fn parse_server_reflexive_candidate(value: &str) -> Option<crate::domain::ConnectionCandidate> {
    let fields = value.split_ascii_whitespace().collect::<Vec<_>>();
    if fields.len() < 8
        || !fields[0].starts_with("candidate:")
        || !fields[2].eq_ignore_ascii_case("UDP")
        || !fields[6].eq_ignore_ascii_case("typ")
        || !fields[7].eq_ignore_ascii_case("srflx")
    {
        return None;
    }
    let ip = fields[4].parse::<std::net::IpAddr>().ok()?;
    let port = fields[5].parse::<u16>().ok()?;
    if port == 0 || !is_public_candidate_ip(ip) {
        return None;
    }
    Some(crate::domain::ConnectionCandidate {
        address: std::net::SocketAddr::new(ip, port).to_string(),
        method: crate::domain::ConnectivityMethod::Internet,
        verified_latency_ms: u64::MAX,
    })
}

fn is_public_candidate_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(ip) => {
            let octets = ip.octets();
            let reserved = octets[0] == 0
                || (octets[0] == 192
                    && ((octets[1] == 0 && octets[2] == 0)
                        || (octets[1] == 2 && octets[2] == 0)
                        || (octets[1] == 88 && octets[2] == 99)))
                || (octets[0] == 198
                    && (matches!(octets[1], 18 | 19) || (octets[1] == 51 && octets[2] == 100)))
                || (octets[0] == 203 && octets[1] == 0 && octets[2] == 113)
                || octets[0] >= 240;
            !ip.is_private()
                && !ip.is_loopback()
                && !ip.is_link_local()
                && !ip.is_multicast()
                && !ip.is_unspecified()
                && !ip.is_broadcast()
                && !reserved
                && !(octets[0] == 100 && (64..=127).contains(&octets[1]))
        }
        std::net::IpAddr::V6(ip) => {
            !ip.is_loopback()
                && !ip.is_multicast()
                && !ip.is_unspecified()
                && !ip.is_unicast_link_local()
                && !(ip.segments()[0] == 0x2001 && ip.segments()[1] == 0x0db8)
                && !(ip.segments()[0] & 0xfe00 == 0xfc00)
        }
    }
}

fn decode_hash(value: &str) -> Option<[u8; 32]> {
    if value.len() != 64 {
        return None;
    }
    let mut result = [0_u8; 32];
    for (index, byte) in result.iter_mut().enumerate() {
        *byte = u8::from_str_radix(value.get(index * 2..index * 2 + 2)?, 16).ok()?;
    }
    Some(result)
}

#[cfg(test)]
mod remote_decision_tests {
    use super::{
        MAX_REMOTE_DECISIONS, is_pending_friend_request_error, remember_decision, take_decision,
    };
    use uuid::Uuid;

    #[test]
    fn crossed_friend_request_error_triggers_incoming_request_flow() {
        assert!(is_pending_friend_request_error("incoming_request_pending"));
        assert!(is_pending_friend_request_error("incoming_request_coming"));
        assert!(!is_pending_friend_request_error("identity_conflict"));
    }

    #[test]
    fn decision_is_retained_until_its_request_signal_arrives() {
        let request_id = Uuid::new_v4();
        let mut decisions = Vec::new();
        remember_decision(&mut decisions, request_id, true, 100);
        assert_eq!(take_decision(&mut decisions, request_id, 101), Some(true));
        assert!(decisions.is_empty());
    }

    #[test]
    fn expired_and_excess_decisions_are_bounded() {
        let mut decisions = Vec::new();
        let expired = Uuid::new_v4();
        remember_decision(&mut decisions, expired, false, 100);
        assert_eq!(take_decision(&mut decisions, expired, 90_101), None);
        for _ in 0..=MAX_REMOTE_DECISIONS {
            remember_decision(&mut decisions, Uuid::new_v4(), false, 100_000);
        }
        assert_eq!(decisions.len(), MAX_REMOTE_DECISIONS);
    }
}

#[cfg(test)]
mod friend_candidate_tests {
    use super::{parse_server_reflexive_candidate, to_device};
    use crate::services::cloudflare::FriendDevice;
    use uuid::Uuid;

    #[test]
    fn friend_presence_candidate_becomes_a_quic_route_only_when_public_and_srflx() {
        let candidate =
            "candidate:1 1 UDP 1677729534 8.8.8.8 53318 typ srflx raddr 192.168.1.2 rport 53318";
        let route = parse_server_reflexive_candidate(candidate).unwrap();
        assert_eq!(route.address, "8.8.8.8:53318");
        assert_eq!(route.method, crate::domain::ConnectivityMethod::Internet);
        assert!(
            parse_server_reflexive_candidate("candidate:1 1 UDP 1 192.168.1.2 53318 typ srflx")
                .is_none()
        );
        assert!(
            parse_server_reflexive_candidate("candidate:1 1 TCP 1 8.8.8.8 53318 typ host")
                .is_none()
        );
    }

    #[test]
    fn registered_friend_keeps_online_state_only_with_a_usable_candidate() {
        let friend = FriendDevice {
            device_uid: Uuid::new_v4(),
            device_id: "ABCD-EFGH".into(),
            display_name: "Friend".into(),
            online: true,
            key_hash: "11".repeat(32),
            certificate_fingerprint: "22".repeat(32),
            platform: "android".into(),
            candidates: vec!["candidate:1 1 UDP 1 8.8.8.8 53318 typ srflx".into()],
        };
        let device = to_device(friend).unwrap();
        assert!(device.available);
        assert_eq!(device.address, "8.8.8.8:53318");
        assert_eq!(device.connection_candidates.len(), 1);
    }
}
