use super::*;

fn config(mobile: bool, peer: Option<Device>) -> Config {
    Config {
        count: 2,
        mobile,
        page: Page::Home,
        peer,
    }
}

fn incoming() -> TransferRequest {
    let mut draft = SendDraft {
        selected_device: Some(uuid::Uuid::from_u128(100)),
        ..Default::default()
    };
    draft.add_text("fixture content".into());
    TransferRequest::from_draft(
        &draft,
        uuid::Uuid::new_v4(),
        "Windows fixture".into(),
        "Windows".into(),
        crate::services::requests::now_ms(),
    )
    .unwrap()
}

#[test]
fn reject_restores_send_and_accept_opens_sender_transfer_screen() {
    for mobile in [false, true] {
        let peer = Peer::start();
        let mut rig = Rig::new(config(mobile, Some(peer.device.clone())));
        let recipient = if mobile {
            format!("Send to {}", peer.device.name)
        } else {
            format!("send-device-{}", peer.device.id)
        };
        rig.press(&recipient);
        assert_eq!(rig.snapshot().lifecycle, RequestState::Idle);
        assert!(peer.events.is_empty(), "selection cannot send");
        rig.press("send-request-submit");
        rig.until(|s| matches!(s.lifecycle, RequestState::WaitingForRecipient(_)));
        let first = peer
            .events
            .recv_timeout(Duration::from_secs(1))
            .unwrap()
            .request;
        assert!(rig.named("Waiting…").is_some());
        assert!(rig.named("outgoing-request").is_none());
        assert!(!rig.snapshot().active);
        peer.inbox
            .decide(first.request_id, Decision::Rejected)
            .unwrap();
        rig.until(|s| s.lifecycle == RequestState::Idle);
        assert_eq!(rig.snapshot().draft.items.len(), 2);
        assert_eq!(rig.snapshot().draft.selected_device, Some(peer.device.id));
        rig.press("send-request-submit");
        rig.until(|s| matches!(s.lifecycle, RequestState::WaitingForRecipient(_)));
        let second = peer
            .events
            .recv_timeout(Duration::from_secs(1))
            .unwrap()
            .request;
        assert_ne!(first.request_id, second.request_id);
        assert_ne!(first.response_token, second.response_token);
        peer.inbox
            .decide(second.request_id, Decision::Accepted)
            .unwrap();
        // The engine starts immediately after approval, so Accepted is transient. The fixture
        // uses Android content URIs which cannot be read by this Windows UI harness; assert the
        // durable result of acceptance rather than the later fixture-driven transfer failure.
        rig.until(|s| {
            s.page == Page::Transfers
                && s.approved
                    .as_ref()
                    .is_some_and(|approved| approved.request.request_id == second.request_id)
        });
        let snapshot = rig.snapshot();
        assert_eq!(snapshot.page, Page::Transfers);
        let approved = snapshot.approved.unwrap();
        assert_eq!(approved.request.request_id, second.request_id);
        assert!(!approved.receiving);
        assert!(rig.named("approved-transfer").is_some());
        assert!(
            !snapshot.active && !snapshot.transfer_command,
            "no simulated engine is started"
        );
    }
}

#[test]
fn receiver_footer_is_horizontal_and_explicit_decisions_are_observable() {
    for mobile in [false, true] {
        for decision in [Decision::Rejected, Decision::Accepted] {
            let mut rig = Rig::new(config(mobile, None));
            let request = incoming();
            let inbox = INBOX.with(|value| value.borrow().clone().unwrap());
            inbox
                .receive(
                    request.clone(),
                    request.recipient_id,
                    "127.0.0.1".parse().unwrap(),
                )
                .unwrap();
            rig.until(|s| !s.incoming.is_empty());
            let cancel = rig.named("incoming-request-reject").unwrap();
            let accept = rig.named("incoming-request-accept").unwrap();
            let footer = rig.named("incoming-request-footer").unwrap();
            assert_eq!(rig.parents[&cancel], footer);
            assert_eq!(rig.parents[&accept], footer);
            let cancel_frame = rig.frames[&cancel];
            let accept_frame = rig.frames[&accept];
            let footer_frame = rig.frames[&footer];
            assert!((cancel_frame.origin.y.0 - accept_frame.origin.y.0).abs() < 1.0);
            assert!(accept_frame.origin.x.0 >= cancel_frame.origin.x.0 + cancel_frame.size.width.0);
            assert!(cancel_frame.size.height.0 >= 48.0 && accept_frame.size.height.0 >= 48.0);
            assert!(cancel_frame.size.width.0 > 60.0 && accept_frame.size.width.0 > 60.0);
            assert!(cancel_frame.size.width.0 < footer_frame.size.width.0 / 2.0);
            assert!(accept_frame.size.width.0 < footer_frame.size.width.0 / 2.0);
            let accept_right = accept_frame.origin.x.0 + accept_frame.size.width.0;
            assert!(
                (footer_frame.size.width.0 - accept_right).abs() < 2.0,
                "footer={footer_frame:?}, cancel={cancel_frame:?}, accept={accept_frame:?}"
            );
            rig.press(if decision == Decision::Accepted {
                "incoming-request-accept"
            } else {
                "incoming-request-reject"
            });
            rig.until(|s| s.incoming.is_empty());
            assert_eq!(
                inbox
                    .status(&DecisionQuery::from(&request), request.recipient_id, false)
                    .unwrap()
                    .decision,
                decision
            );
            let snapshot = rig.snapshot();
            assert!(!snapshot.active && !snapshot.transfer_command);
            if decision == Decision::Accepted {
                assert!(snapshot.approved.unwrap().receiving);
                assert_eq!(snapshot.page, Page::Transfers);
                assert!(rig.named("approved-transfer").is_some());
            } else {
                assert!(snapshot.approved.is_none());
                assert_eq!(snapshot.draft.items.len(), 2);
                assert_eq!(snapshot.page, Page::Home);
            }
        }
    }
}

#[test]
fn an_accepted_sender_can_receive_the_next_android_request_without_closing_old_screen() {
    let peer = Peer::start();
    let mut rig = Rig::new(config(false, Some(peer.device.clone())));
    rig.press("send-request-submit");
    rig.until(|s| matches!(s.lifecycle, RequestState::WaitingForRecipient(_)));
    let sent = peer
        .events
        .recv_timeout(Duration::from_secs(1))
        .unwrap()
        .request;
    peer.inbox
        .decide(sent.request_id, Decision::Accepted)
        .unwrap();
    // Accepted is transient once the sender engine starts; the Android URI fixture is not
    // readable on Windows, so verify that approval mounted the right transfer session.
    rig.until(|s| {
        s.page == Page::Transfers
            && s.approved
                .as_ref()
                .is_some_and(|approved| approved.request.request_id == sent.request_id)
    });

    let mut incoming = incoming();
    incoming.sender_name = "Android reverse request".into();
    incoming.sender_platform = "Android".into();
    let inbox = INBOX.with(|value| value.borrow().clone().unwrap());
    inbox
        .receive(
            incoming.clone(),
            incoming.recipient_id,
            "127.0.0.1".parse().unwrap(),
        )
        .unwrap();
    rig.until(|s| !s.incoming.is_empty());
    assert!(rig.named("incoming-request").is_some());
    assert!(rig.named("outgoing-request").is_none());
    // The first fixture transfer ends asynchronously; keep the existing concurrency gate and
    // accept the next request only after that session reaches a terminal state.
    rig.until(|s| s.can_accept);
    rig.press("incoming-request-accept");
    rig.until(|s| {
        s.approved
            .as_ref()
            .is_some_and(|approved| approved.receiving)
    });
    let approved = rig.snapshot().approved.unwrap();
    assert_eq!(approved.request.request_id, incoming.request_id);
    assert_eq!(
        inbox
            .status(
                &DecisionQuery::from(&incoming),
                incoming.recipient_id,
                false
            )
            .unwrap()
            .decision,
        Decision::Accepted
    );
}

#[test]
fn a_live_incoming_request_replaces_an_outgoing_error_dialog() {
    let mut rig = Rig::new(config(false, None));
    rig.press("seed-outgoing-error");
    assert!(rig.named("outgoing-request").is_some());
    let request = incoming();
    let inbox = INBOX.with(|value| value.borrow().clone().unwrap());
    inbox
        .receive(
            request.clone(),
            request.recipient_id,
            "127.0.0.1".parse().unwrap(),
        )
        .unwrap();
    rig.until(|s| !s.incoming.is_empty());
    assert!(rig.named("incoming-request").is_some());
    assert!(rig.named("outgoing-request").is_none());
    rig.press("incoming-request-accept");
    rig.until(|s| {
        s.approved
            .as_ref()
            .is_some_and(|approved| approved.receiving)
    });
    assert_eq!(
        inbox
            .status(&DecisionQuery::from(&request), request.recipient_id, false)
            .unwrap()
            .decision,
        Decision::Accepted
    );
}

#[test]
fn an_orphan_notice_never_renders_a_close_only_outgoing_dialog() {
    let mut rig = Rig::new(config(false, None));
    rig.press("seed-orphan-notice");
    assert!(rig.named("outgoing-request").is_none());
    assert!(rig.named("incoming-request").is_none());
    let request = incoming();
    let inbox = INBOX.with(|value| value.borrow().clone().unwrap());
    inbox
        .receive(
            request.clone(),
            request.recipient_id,
            "127.0.0.1".parse().unwrap(),
        )
        .unwrap();
    rig.until(|s| !s.incoming.is_empty());
    assert!(rig.named("incoming-request-accept").is_some());
    assert!(rig.named("outgoing-request").is_none());
    rig.press("incoming-request-accept");
    rig.until(|s| {
        s.approved
            .as_ref()
            .is_some_and(|approved| approved.receiving)
    });
}

#[test]
fn cancelled_sender_request_dismisses_receiver_and_cannot_be_accepted() {
    let mut rig = Rig::new(config(true, None));
    let request = incoming();
    let inbox = INBOX.with(|value| value.borrow().clone().unwrap());
    inbox
        .receive(
            request.clone(),
            request.recipient_id,
            "127.0.0.1".parse().unwrap(),
        )
        .unwrap();
    rig.until(|s| !s.incoming.is_empty());
    assert_eq!(
        inbox
            .status(&DecisionQuery::from(&request), request.recipient_id, true)
            .unwrap()
            .decision,
        Decision::Cancelled
    );
    assert_eq!(
        inbox.decide(request.request_id, Decision::Accepted),
        Err(RequestError::Cancelled)
    );
    rig.until(|s| s.incoming.is_empty());
    assert!(rig.named("incoming-request").is_none());
    assert!(rig.snapshot().approved.is_none());
}
