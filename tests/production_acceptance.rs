//! Uses the library's production storage path (no `cfg(test)` service substitutes).
use nsh_app_dosend::{
    app::{AppState, requests},
    domain::{request::*, send::SendDraft},
    services::{
        discovery::identity::LocalIdentity,
        requests::{Inbox, http},
        transfer::receiver,
    },
};
use nsh_core::{
    ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId,
    element::{Environment, Root},
    prelude::*,
};
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Default)]
struct Snapshot {
    pending: usize,
    busy: bool,
    accepted: bool,
    completed: bool,
    session_id: Option<uuid::Uuid>,
    error: Option<String>,
}
thread_local! {
    static INBOX: RefCell<Option<(Inbox, uuid::Uuid)>> = const { RefCell::new(None) };
    static SNAPSHOT: RefCell<Snapshot> = RefCell::new(Snapshot::default());
    static DATA_ROOT: RefCell<Option<std::path::PathBuf>> = const { RefCell::new(None) };
}

#[component]
fn Receiver() -> impl IntoElement {
    DATA_ROOT.with(|root| {
        if let Some(root) = root.borrow().as_ref() {
            let mut settings = nsh_app_dosend::services::settings::load();
            settings.receive.destination =
                nsh_app_dosend::services::settings::ReceiveDestination::DesktopDirectory(
                    root.join("received"),
                );
            let _ = nsh_app_dosend::services::settings::save(&settings);
        }
    });
    let state = AppState::new();
    state.notifications.set(false);
    let identity = LocalIdentity::load_or_create("Receiver fixture").unwrap();
    let inbox = requests::install(state);
    INBOX.with(|value| *value.borrow_mut() = Some((inbox, identity.id)));
    effect(move || {
        SNAPSHOT.with(|value| {
            *value.borrow_mut() = Snapshot {
                pending: state.incoming_requests.get().len(),
                busy: state.incoming_response_busy.get().is_some(),
                accepted: state.approved_transfer.get().is_some(),
                completed: state.approved_transfer.with(|session| {
                    session.as_ref().is_some_and(|session| {
                        session.progress.status
                            == nsh_app_dosend::domain::transfer::Status::Completed
                    })
                }),
                session_id: state
                    .approved_transfer
                    .with(|session| session.as_ref().map(|session| session.request.request_id)),
                error: state.incoming_error.get(),
            }
        })
    });
    nsh_base::button().test_id("accept").on_press(move || {
        let id = state.incoming_requests.get_untracked()[0]
            .request
            .request_id;
        requests::respond_incoming(state, id, Decision::Accepted);
    })
}

fn pump(core: &mut Core<ApproxTextEngine>) -> Option<NodeId> {
    core.run_component_tasks();
    core.commit().and_then(|batch| {
        batch.items.into_iter().find_map(|item| match item {
            MountItem::ViewProps { id, props } if props.test_id.as_deref() == Some("accept") => {
                Some(id)
            }
            _ => None,
        })
    })
}

fn until(core: &mut Core<ApproxTextEngine>, predicate: impl Fn(&Snapshot) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        pump(core);
        let snapshot = SNAPSHOT.with(|value| value.borrow().clone());
        if predicate(&snapshot) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "acceptance did not settle: {snapshot:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn accepting_with_production_storage_survives_background_work() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let root = std::env::temp_dir().join(format!("dosend-acceptance-{}", uuid::Uuid::new_v4()));
    let size = nsh_core::Size {
        width: nsh_core::Points(800.0),
        height: nsh_core::Points(720.0),
    };
    let mut core = Core::new(ApproxTextEngine, size);
    core.set_task_runtime(runtime.handle().clone());
    core.set_data_dir(Some(root.clone()));
    core.set_environment(Environment {
        window: size,
        ..Default::default()
    });
    DATA_ROOT.with(|data_root| *data_root.borrow_mut() = Some(root.clone()));
    core.mount_root(&Root::of::<Receiver>());
    let accept = pump(&mut core).unwrap();
    let (inbox, recipient) = INBOX.with(|value| value.borrow().clone().unwrap());
    let mut draft = SendDraft {
        selected_device: Some(recipient),
        ..Default::default()
    };
    let payload = b"owned regression fixture";
    draft.add_text(String::from_utf8(payload.to_vec()).unwrap());
    let request = TransferRequest::from_draft(
        &draft,
        uuid::Uuid::new_v4(),
        "Sender fixture".into(),
        "Windows".into(),
        nsh_app_dosend::services::requests::now_ms(),
    )
    .unwrap();
    inbox
        .receive(request.clone(), recipient, "127.0.0.1".parse().unwrap())
        .unwrap();
    until(&mut core, |snapshot| snapshot.pending == 1);
    assert!(core.component_event(accept, EventKind::Press, &EventPayload::None));
    until(&mut core, |snapshot| {
        snapshot.accepted || snapshot.error.is_some()
    });
    let snapshot = SNAPSHOT.with(|value| value.borrow().clone());
    assert!(
        snapshot.accepted,
        "production acceptance failed: {snapshot:?}"
    );
    assert!(!snapshot.busy);
    assert_eq!(
        inbox
            .status(&DecisionQuery::from(&request), recipient, false)
            .unwrap()
            .decision,
        Decision::Accepted
    );
    let stored = std::fs::read_to_string(root.join("transfer-sessions-v1.json")).unwrap();
    assert!(
        !stored.contains(&request.response_token.to_string()),
        "stored credentials must be encrypted"
    );
    let received_root = root.join("received");
    let output = received_root.clone();
    let receiver_inbox = inbox.clone();
    let upload_request = request.clone();
    // Exercise the real receiver and final checkpoint from a plain background thread.
    std::thread::spawn(move || {
        let mut packet = format!(
            "PUT /v1/transfer/{}/files/{} HTTP/1.1\r\nContent-Type: application/octet-stream\r\nAuthorization: Bearer {}\r\nContent-Length: {}\r\nX-Dosend-File-Length: {}\r\n\r\n",
            upload_request.request_id, upload_request.items[0].id, upload_request.response_token,
            payload.len() + 32, payload.len()
        ).into_bytes();
        packet.extend_from_slice(payload);
        packet.extend_from_slice(blake3::hash(payload).as_bytes());
        let mut stream = std::io::Cursor::new(packet);
        let head = http::read_head(&mut stream, 1024).unwrap();
        let upload = receiver::authorize_upload(head, &receiver_inbox, recipient, [0; 32]).unwrap();
        receiver::receive_authorized(&mut stream, upload, &receiver_inbox, recipient, Some(&output)).unwrap();
    }).join().unwrap();
    until(&mut core, |snapshot| snapshot.completed);
    let received = std::fs::read_dir(received_root)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(std::fs::read(received).unwrap(), payload);

    // A completed session must not prevent the next incoming acceptance.
    let mut next = request.clone();
    next.request_id = uuid::Uuid::new_v4();
    next.response_token = uuid::Uuid::new_v4();
    inbox
        .receive(next.clone(), recipient, "127.0.0.1".parse().unwrap())
        .unwrap();
    until(&mut core, |snapshot| snapshot.pending == 1);
    assert!(core.component_event(accept, EventKind::Press, &EventPayload::None));
    until(&mut core, |snapshot| {
        snapshot.session_id == Some(next.request_id) || snapshot.error.is_some()
    });
    assert_eq!(
        SNAPSHOT.with(|value| value.borrow().session_id),
        Some(next.request_id)
    );
    let cancel_inbox = inbox.clone();
    std::thread::spawn(move || {
        cancel_inbox
            .cancel_transfer_authenticated(next.request_id, next.response_token, recipient, [0; 32])
            .unwrap()
    })
    .join()
    .unwrap();
    drop(core);
    drop(inbox);
    if root.exists() {
        std::fs::remove_dir_all(root).unwrap();
    }
}
