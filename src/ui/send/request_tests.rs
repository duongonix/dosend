//! Engine-mounted regression checks. This is not an Android screenshot/runtime claim.
mod decisions;
mod pin;
mod transfer_ui;
use crate::{
    app::{AppState, DialogKind, Page, requests},
    domain::{Device, request::*, send::*},
    services::{
        discovery::{DiscoveryStatus, test_support::Peer},
        requests::{Inbox, IncomingRequest},
    },
    ui,
};
use nsh_core::{
    ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, ViewKind, ViewProps,
    element::{Environment, Root},
    prelude::*,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    time::{Duration, Instant},
};

#[derive(Clone)]
struct Config {
    count: usize,
    mobile: bool,
    page: Page,
    peer: Option<Device>,
}
#[derive(Clone, Debug)]
struct Snapshot {
    draft: SendDraft,
    lifecycle: RequestState,
    dialog: Option<DialogKind>,
    incoming: Vec<IncomingRequest>,
    active: bool,
    transfer_command: bool,
    request_command: bool,
    page: Page,
    attempt: Option<requests::Attempt>,
    approved: Option<requests::ApprovedTransfer>,
    can_accept: bool,
}
thread_local! {
    static CONFIG: RefCell<Config> = const { RefCell::new(Config { count: 1, mobile: true, page: Page::Home, peer: None }) };
    static SNAPSHOT: RefCell<Option<Snapshot>> = const { RefCell::new(None) };
    static INBOX: RefCell<Option<Inbox>> = const { RefCell::new(None) };
}
#[component]
fn Harness() -> impl IntoElement {
    let config = CONFIG.with(|c| c.borrow().clone());
    let state = AppState::new();
    state
        .network_status
        .set(crate::app::NetworkServiceStatus::Running);
    crate::i18n::set_locale("en");
    state.page.set(config.page);
    state.notifications.set(true); // Core reports unavailable; in-app events must still work.
    let local_id = crate::services::discovery::tls::local_identity_id().unwrap();
    state.discovery.update(|snapshot| {
        snapshot.local.id = Some(local_id);
        snapshot.local.name = "Test sender".into();
        snapshot.local.platform = "Windows".into();
        snapshot.status = DiscoveryStatus::Ready;
        if let Some(peer) = config.peer {
            snapshot.devices = vec![peer];
        }
    });
    super::open_flow(state);
    state.send_draft.update(|draft| {
        for index in 0..config.count {
            draft.append_documents(vec![SelectedItem::android_document(
                format!("content://provider/{index}"),
                true,
                format!("ảnh {index}.png"),
                Some(1024),
                Some("image/png".into()),
                false,
            )]);
        }
        draft.selected_device = state
            .discovery
            .with_untracked(|s| s.devices.first().map(|d| d.id));
    });
    state.send_flow.set(Some(SendFlowStep::RecipientSelection));
    let inbox = requests::install(state);
    INBOX.with(|value| *value.borrow_mut() = Some(inbox));
    effect(move || {
        SNAPSHOT.with(|value| {
            *value.borrow_mut() = Some(Snapshot {
                draft: state.send_draft.get(),
                lifecycle: state.request_state.get(),
                dialog: state.dialog.get(),
                incoming: state.incoming_requests.get(),
                active: state.active_transfer.get().is_some(),
                transfer_command: state.transfer_command.get().is_some(),
                request_command: state.request_command.get().is_some(),
                page: state.page.get(),
                attempt: state.request_attempt.get(),
                approved: state.approved_transfer.get(),
                can_accept: state.can_accept_request(),
            })
        })
    });
    let has_approved = computed(move || state.approved_transfer.with(|s| s.is_some()));
    let mobile_dialog = config.mobile;
    view()
        .h_full()
        .flex_col()
        .child(
            nsh_base::button()
                .test_id("seed-accepted")
                .on_press(move || {
                    let draft = state.send_draft.get_untracked();
                    let request = TransferRequest::from_draft(
                        &draft,
                        crate::services::discovery::tls::local_identity_id().unwrap(),
                        "Test sender".into(),
                        "Windows".into(),
                        0,
                    )
                    .unwrap();
                    requests::enter_transfer(state, request, false);
                }),
        )
        .child(
            nsh_base::button()
                .test_id("seed-progress")
                .on_press(move || {
                    use crate::domain::transfer::{FileProgress, Progress, Status};
                    let Some(session) = state.approved_transfer.get_untracked() else {
                        return;
                    };
                    let files = session
                        .request
                        .items
                        .iter()
                        .enumerate()
                        .map(|(index, item)| {
                            (
                                item.id,
                                FileProgress {
                                    bytes: if index == 0 {
                                        item.size_bytes.unwrap_or(0)
                                    } else {
                                        512
                                    },
                                    speed: if index == 0 { 0 } else { 1024 },
                                    status: if index == 0 {
                                        Status::Completed
                                    } else {
                                        Status::Transferring
                                    },
                                },
                            )
                        })
                        .collect();
                    assert!(requests::apply_progress(
                        state,
                        session.request.request_id,
                        Progress {
                            status: Status::Transferring,
                            sequence: 1,
                            files
                        }
                    ));
                }),
        )
        .child(
            nsh_base::button()
                .test_id("seed-complete")
                .on_press(move || {
                    use crate::domain::transfer::{FileProgress, Progress, Status};
                    let Some(session) = state.approved_transfer.get_untracked() else {
                        return;
                    };
                    let files = session
                        .request
                        .items
                        .iter()
                        .map(|item| {
                            (
                                item.id,
                                FileProgress {
                                    bytes: item.size_bytes.unwrap_or(0),
                                    speed: 0,
                                    status: Status::Completed,
                                },
                            )
                        })
                        .collect();
                    assert!(requests::apply_progress(
                        state,
                        session.request.request_id,
                        Progress {
                            status: Status::Completed,
                            sequence: 2,
                            files
                        }
                    ));
                }),
        )
        .child(
            nsh_base::button()
                .test_id("seed-outgoing-error")
                .on_press(move || {
                    state.request_state.set(RequestState::Failed(
                        uuid::Uuid::new_v4(),
                        RequestError::Unreachable,
                    ));
                    state.request_visible.set(true);
                }),
        )
        .child(
            nsh_base::button()
                .test_id("seed-orphan-notice")
                .on_press(move || {
                    state.request_state.set(RequestState::Idle);
                    state.incoming_visible.set(Some(uuid::Uuid::new_v4()));
                    state.request_visible.set(true);
                }),
        )
        .child(
            nsh_base::button()
                .test_id("seed-pin-dialog")
                .on_press(move || {
                    state.show_sender_pin_challenge(crate::services::security::PinChallenge {
                        challenge_id: uuid::Uuid::new_v4(),
                        request_id: uuid::Uuid::new_v4(),
                        sender_id: uuid::Uuid::new_v4(),
                        recipient_id: uuid::Uuid::new_v4(),
                        nonce_hex: "00".into(),
                        salt_hex: "00".into(),
                        iterations: 1,
                        expires_at_unix_ms: 0,
                    })
                }),
        )
        .child(
            nsh_base::button()
                .test_id("refresh-only")
                .on_press(move || {
                    state
                        .discovery
                        .update(|snapshot| snapshot.devices.reverse());
                    // Change the reactive locale without racing rust-i18n's process-global test locale.
                    state.language.set(crate::app::AppLanguage::Vietnamese);
                }),
        )
        .child(dynamic(move || {
            let _language = state.language.get();
            if has_approved.get() {
                super::approved::screen_with_layout(state, config.mobile)
            } else if config.mobile {
                super::recipients::mobile_screen(state)
            } else {
                ui::dialogs::dialog_layer(state).into_element()
            }
        }))
        .child(if mobile_dialog {
            ui::dialogs::dialog_layer(state).into_element()
        } else {
            view().hidden().into_element()
        })
        .child(ui::request_notice::layer(state))
}
struct Rig {
    core: Core<ApproxTextEngine>,
    _runtime: tokio::runtime::Runtime,
    props: HashMap<NodeId, ViewProps>,
    kinds: HashMap<NodeId, ViewKind>,
    parents: HashMap<NodeId, NodeId>,
    frames: HashMap<NodeId, nsh_core::Bounds<nsh_core::Points>>,
}
impl Rig {
    fn new(config: Config) -> Self {
        CONFIG.with(|value| *value.borrow_mut() = config);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .build()
            .unwrap();
        let size = nsh_core::Size {
            width: nsh_core::Points(420.0),
            height: nsh_core::Points(860.0),
        };
        let mut core = Core::new(ApproxTextEngine, size);
        core.set_task_runtime(runtime.handle().clone());
        core.set_environment(Environment {
            window: size,
            ..Default::default()
        });
        core.mount_root(&Root::of::<Harness>());
        let mut rig = Self {
            core,
            _runtime: runtime,
            props: HashMap::new(),
            kinds: HashMap::new(),
            parents: HashMap::new(),
            frames: HashMap::new(),
        };
        rig.pump();
        rig
    }
    fn pump(&mut self) {
        self.core.run_component_tasks();
        if let Some(batch) = self.core.commit() {
            for item in batch.items {
                match item {
                    MountItem::Create { id, kind } => {
                        self.kinds.insert(id, kind);
                    }
                    MountItem::ViewProps { id, props } => {
                        self.props.insert(id, *props);
                    }
                    MountItem::AccessibilityLabel { id, label } => {
                        if let Some(props) = self.props.get_mut(&id) {
                            props.accessibility.label = label;
                        }
                    }
                    MountItem::Insert { parent, child, .. } => {
                        self.parents.insert(child, parent);
                    }
                    MountItem::Frame { id, frame } => {
                        self.frames.insert(id, frame);
                    }
                    MountItem::Delete { id } => {
                        self.kinds.remove(&id);
                        self.props.remove(&id);
                        self.frames.remove(&id);
                        self.parents.remove(&id);
                    }
                    _ => {}
                }
            }
        }
    }
    fn named(&self, name: &str) -> Option<NodeId> {
        self.props
            .iter()
            .find(|(_, p)| {
                p.test_id.as_deref() == Some(name) || p.accessibility.label.as_deref() == Some(name)
            })
            .map(|(id, _)| *id)
    }
    fn press(&mut self, name: &str) {
        let id = self
            .named(name)
            .unwrap_or_else(|| panic!("missing control {name}"));
        assert!(
            self.core
                .component_event(id, EventKind::Press, &EventPayload::None)
        );
        self.pump();
    }
    fn scroll_files(&mut self, offset: f32) {
        let list = self
            .named("mobile-selected-files-scroll")
            .or_else(|| self.named("send-files-scroll"))
            .unwrap();
        self.core.set_scroll_offset(
            list,
            nsh_core::Point {
                x: nsh_core::Points(0.0),
                y: nsh_core::Points(offset),
            },
            0,
        );
        self.pump();
    }
    fn top(&self, mut id: NodeId) -> f32 {
        let mut y = 0.0;
        loop {
            if let Some(frame) = self.frames.get(&id) {
                y += frame.origin.y.0;
            }
            let Some(parent) = self.parents.get(&id) else {
                return y;
            };
            id = *parent;
        }
    }
    fn visible_file_ids(&self) -> Vec<String> {
        let mobile = self.named("mobile-selected-files-scroll");
        let list = mobile.or_else(|| self.named("send-files-scroll")).unwrap();
        let prefix = if mobile.is_some() {
            "mobile-selected-item-"
        } else {
            "selected-item-"
        };
        let height = if mobile.is_some() { 48.0 } else { 40.0 };
        let top = self.top(list);
        let bottom = top + self.frames[&list].size.height.0;
        let mut ids = self
            .props
            .iter()
            .filter_map(|(id, props)| {
                let name = props.test_id.as_ref()?.strip_prefix(prefix)?;
                let y = self.top(*id);
                (y >= top && y + height <= bottom).then(|| (y, name.to_owned()))
            })
            .collect::<Vec<_>>();
        ids.sort_by(|a, b| a.0.total_cmp(&b.0));
        ids.into_iter().map(|(_, id)| id).collect()
    }
    fn snapshot(&self) -> Snapshot {
        SNAPSHOT.with(|value| value.borrow().clone().unwrap())
    }
    fn until(&mut self, predicate: impl Fn(&Snapshot) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            self.pump();
            if predicate(&self.snapshot()) {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "request did not settle: {:?}",
                self.snapshot()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[test]
fn mobile_document_rows_have_real_heights_and_scroll_only_after_five_items() {
    for count in [1, 4, 12] {
        let rig = Rig::new(Config {
            count,
            mobile: true,
            page: Page::Home,
            peer: None,
        });
        let snapshot = rig.snapshot();
        assert_eq!(snapshot.draft.items.len(), count);
        assert_eq!(snapshot.draft.total_size().known_bytes, count as u64 * 1024);
        let visible = rig
            .props
            .iter()
            .filter(|(_, p)| {
                p.test_id
                    .as_deref()
                    .is_some_and(|id| id.starts_with("mobile-selected-item-"))
            })
            .collect::<Vec<_>>();
        assert!(!visible.is_empty(), "real picked document rows must mount");
        for (id, _) in visible {
            assert!(rig.frames[id].size.height.0 >= 48.0, "row collapsed");
        }
        assert_eq!(
            rig.named("mobile-selected-files-scroll").is_some(),
            count > 5
        );
        if count > 5 {
            let id = rig.named("mobile-selected-files-scroll").unwrap();
            assert_eq!(rig.frames[&id].size.height.0, 240.0);
        }
    }
}

#[test]
fn recycled_rows_follow_remaining_item_ids_after_scroll_and_removal() {
    for mobile in [true, false] {
        let mut rig = Rig::new(Config {
            count: 32,
            mobile,
            page: Page::Home,
            peer: None,
        });
        let height = if mobile { 48.0 } else { 40.0 };
        rig.scroll_files(27.0 * height);
        rig.scroll_files(0.0);
        let removed = rig.snapshot().draft.items[1].id;
        rig.press(&format!("remove-selected-item-{}", removed.0));
        rig.pump();
        let snapshot = rig.snapshot();
        assert_eq!(snapshot.draft.items.len(), 31);
        let visible = rig.visible_file_ids();
        for item in snapshot.draft.items.iter().take(5) {
            assert!(
                visible.contains(&item.id.0.to_string()),
                "remaining item {} vanished (mobile={mobile}); visible IDs: {:?}",
                item.display_name,
                visible
            );
        }
    }
}

#[test]
fn selecting_recipient_requires_explicit_submit_and_waits_for_real_tls_ack() {
    let peer = Peer::start();
    let mut rig = Rig::new(Config {
        count: 2,
        mobile: false,
        page: Page::Home,
        peer: Some(peer.device.clone()),
    });
    assert_eq!(rig.snapshot().lifecycle, RequestState::Idle);
    rig.press("refresh-only"); // Locale/discovery rerenders cannot send.
    assert!(peer.events.try_recv().is_err());
    let id = format!("send-device-{}", peer.device.id);
    rig.press(&id);
    assert_eq!(rig.snapshot().lifecycle, RequestState::Idle);
    assert!(peer.events.try_recv().is_err());
    rig.press("send-request-submit");
    rig.until(|snapshot| matches!(snapshot.lifecycle, RequestState::WaitingForRecipient(_)));
    let snapshot = rig.snapshot();
    assert_eq!(snapshot.dialog, Some(DialogKind::Send));
    assert!(rig.named("send-request-submit").is_some());
    assert!(!snapshot.active && !snapshot.transfer_command);
    assert_eq!(
        peer.events
            .recv_timeout(Duration::from_secs(1))
            .unwrap()
            .request
            .item_count,
        2
    );
    assert!(rig.named("outgoing-request").is_none());
    assert!(rig.named("Waiting…").is_some());
    // A stale row event cannot duplicate or retarget a waiting request.
    let row = rig.named(&id).unwrap();
    let _ = rig
        .core
        .component_event(row, EventKind::Press, &EventPayload::None);
    rig.pump();
    assert!(peer.events.try_recv().is_err());
    assert_eq!(rig.snapshot().attempt, snapshot.attempt);
    assert!(!rig.snapshot().request_command);
}

#[test]
fn incoming_event_mounts_global_notice_on_any_page_without_starting_transfer() {
    for page in [
        Page::Home,
        Page::Transfers,
        Page::History,
        Page::Devices,
        Page::Settings,
    ] {
        let mut rig = Rig::new(Config {
            count: 1,
            mobile: true,
            page,
            peer: None,
        });
        let mut draft = SendDraft {
            selected_device: Some(uuid::Uuid::from_u128(100)),
            ..Default::default()
        };
        draft.add_text("secret content".into());
        let request = TransferRequest::from_draft(
            &draft,
            uuid::Uuid::new_v4(),
            "Android peer".into(),
            "Android".into(),
            crate::services::requests::now_ms(),
        )
        .unwrap();
        let inbox = INBOX.with(|value| value.borrow().clone().unwrap());
        inbox
            .receive_authenticated(
                request.clone(),
                request.recipient_id,
                "127.0.0.1".parse().unwrap(),
                [0x42; 32],
            )
            .unwrap();
        rig.until(|snapshot| !snapshot.incoming.is_empty());
        std::thread::sleep(Duration::from_millis(650));
        rig.pump();
        assert!(rig.named("incoming-request").is_some());
        let snapshot = rig.snapshot();
        assert_eq!(snapshot.page, page);
        assert_eq!(snapshot.incoming[0].request, request);
        assert_eq!(
            snapshot.incoming[0].state,
            RequestState::Received(request.request_id)
        );
        assert_eq!(snapshot.draft.items.len(), 1);
        assert!(!snapshot.active && !snapshot.transfer_command);
        rig.press("incoming-request-reject");
        assert!(rig.snapshot().incoming.is_empty());
        assert!(rig.named("incoming-request").is_none());
    }
}
