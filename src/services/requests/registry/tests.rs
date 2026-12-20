use super::*;
fn request() -> TransferRequest {
    let mut draft = crate::domain::send::SendDraft {
        selected_device: Some(Uuid::new_v4()),
        ..Default::default()
    };
    draft.add_text("metadata only".into());
    TransferRequest::from_draft(
        &draft,
        Uuid::new_v4(),
        "Phone".into(),
        "Android".into(),
        1000,
    )
    .unwrap()
}
#[test]
fn deduplicates_and_expires_without_duplicating_events() {
    let (inbox, events) = Inbox::new();
    let request = request();
    let now = Instant::now();
    let ip = "127.0.0.1".parse().unwrap();
    assert_eq!(
        inbox
            .receive_at(request.clone(), request.recipient_id, ip, 1000, now)
            .unwrap()
            .status,
        AckStatus::Received
    );
    assert_eq!(
        inbox
            .receive_at(request.clone(), request.recipient_id, ip, 1000, now)
            .unwrap()
            .status,
        AckStatus::Duplicate
    );
    assert_eq!(events.len(), 1);
    assert_eq!(
        inbox.receive_at(
            request.clone(),
            request.recipient_id,
            ip,
            61_000,
            now + Duration::from_secs(60)
        ),
        Err(RequestError::Expired)
    );
    let mut altered = request.clone();
    altered.items[0].name = "changed.txt".into();
    assert_eq!(
        inbox.receive_at(altered, request.recipient_id, ip, 1000, now),
        Err(RequestError::InvalidRequest)
    );
}
#[test]
fn bounds_inbox_and_rate_even_when_sender_id_changes() {
    let (inbox, events) = Inbox::new();
    let now = Instant::now();
    for _ in 0..8 {
        let r = request();
        assert!(
            inbox
                .receive_at(
                    r.clone(),
                    r.recipient_id,
                    "127.0.0.1".parse().unwrap(),
                    1000,
                    now
                )
                .is_ok()
        );
    }
    let r = request();
    assert_eq!(
        inbox.receive_at(
            r.clone(),
            r.recipient_id,
            "127.0.0.1".parse().unwrap(),
            1000,
            now
        ),
        Err(RequestError::Busy)
    );
    assert_eq!(events.len(), 8);
}

#[test]
fn upload_is_rejected_until_the_recipient_accepts_the_request() {
    let (inbox, _events) = Inbox::new();
    let mut request = request();
    let now = super::super::now_ms();
    request.expires_at_unix_ms = now + 60_000;
    inbox
        .receive_at(
            request.clone(),
            request.recipient_id,
            "127.0.0.1".parse().unwrap(),
            now,
            Instant::now(),
        )
        .unwrap();
    let file = &request.items[0];
    assert_eq!(
        inbox.begin_upload(
            request.request_id,
            request.response_token,
            request.recipient_id,
            file.id,
            file.size_bytes.unwrap(),
        ),
        Err(RequestError::PolicyRejected)
    );
    inbox
        .decide(request.request_id, Decision::Accepted)
        .unwrap();
    assert!(
        inbox
            .begin_upload(
                request.request_id,
                request.response_token,
                request.recipient_id,
                file.id,
                file.size_bytes.unwrap(),
            )
            .is_ok()
    );
}

#[test]
fn accepted_session_and_verified_file_state_restore_after_registry_rebuild() {
    let identity =
        crate::services::discovery::identity::LocalIdentity::load_or_create("test").unwrap();
    let mut draft = crate::domain::send::SendDraft {
        selected_device: Some(identity.id),
        ..Default::default()
    };
    draft.add_text("restorable payload".into());
    let now_ms = super::super::now_ms();
    let mut request = TransferRequest::from_draft(
        &draft,
        Uuid::new_v4(),
        "Test sender".into(),
        "Windows".into(),
        now_ms,
    )
    .unwrap();
    request.expires_at_unix_ms = now_ms + 60_000;
    let (inbox, _events) = Inbox::new();
    inbox
        .receive_at(
            request.clone(),
            identity.id,
            "127.0.0.1".parse().unwrap(),
            now_ms,
            Instant::now(),
        )
        .unwrap();
    inbox
        .decide(request.request_id, Decision::Accepted)
        .unwrap();
    inbox
        .begin_upload(
            request.request_id,
            request.response_token,
            identity.id,
            request.items[0].id,
            request.items[0].size_bytes.unwrap(),
        )
        .unwrap();
    inbox
        .complete_upload(
            request.request_id,
            request.response_token,
            identity.id,
            request.items[0].id,
            request.items[0].size_bytes.unwrap(),
        )
        .unwrap();

    let restored = super::persistence::restore();
    let entry = restored.get(&request.request_id).unwrap();
    assert_eq!(entry.decision, Decision::Accepted);
    assert!(entry.completed.contains(&request.items[0].id));
    assert_eq!(entry.progress.status, Status::Completed);
    super::persistence::remove(request.request_id);
}
