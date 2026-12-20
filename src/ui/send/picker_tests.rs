//! Native-picker protocol and rendered-dialog regression tests in NSH Core.
use crate::{
    app::{AppLanguage, AppState, DialogKind},
    domain::send::{SendDraft, SendFlowStep},
    ui,
};
use nsh_core::{
    ApproxTextEngine, Command, Core, EventKind, EventPayload, MountItem, NodeId, ROOT_ID, ViewKind,
    ViewProps,
    element::{Environment, Root},
    prelude::*,
};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    fs,
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone)]
struct Snapshot {
    draft: SendDraft,
    busy: bool,
    flow: Option<SendFlowStep>,
    dialog: Option<DialogKind>,
}
thread_local! { static SNAPSHOT: RefCell<Option<Snapshot>> = const { RefCell::new(None) }; }

#[component]
fn PickerHarness() -> impl IntoElement {
    let state = AppState::new();
    state.language.set(AppLanguage::English);
    crate::i18n::set_locale("en");
    super::install_metadata_dispatcher(state);
    super::open_flow(state);
    effect(move || {
        SNAPSHOT.with(|value| {
            *value.borrow_mut() = Some(Snapshot {
                draft: state.send_draft.get(),
                busy: state.send_busy.get(),
                flow: state.send_flow.get(),
                dialog: state.dialog.get(),
            })
        });
    });
    view().flex_1().child(ui::desktop::desktop_layout(state))
}

struct Rig {
    core: Core<ApproxTextEngine>,
    _runtime: tokio::runtime::Runtime,
    props: HashMap<NodeId, ViewProps>,
    parents: HashMap<NodeId, NodeId>,
    kinds: HashMap<NodeId, ViewKind>,
    requests: VecDeque<u32>,
    deleted: Vec<NodeId>,
    modal_animations: HashMap<NodeId, nsh_core::ModalAnimation>,
}

impl Rig {
    fn new() -> Self {
        SNAPSHOT.with(|value| *value.borrow_mut() = None);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .build()
            .unwrap();
        let size = nsh_core::Size {
            width: nsh_core::Points(1000.0),
            height: nsh_core::Points(760.0),
        };
        let mut core = Core::new(ApproxTextEngine, size);
        core.set_task_runtime(runtime.handle().clone());
        core.set_environment(Environment {
            window: size,
            file_requests: true,
            ..Default::default()
        });
        core.mount_root(&Root::of::<PickerHarness>());
        let mut rig = Self {
            core,
            _runtime: runtime,
            props: HashMap::new(),
            parents: HashMap::new(),
            kinds: HashMap::new(),
            requests: VecDeque::new(),
            deleted: Vec::new(),
            modal_animations: HashMap::new(),
        };
        rig.pump();
        rig
    }

    fn pump(&mut self) {
        self.core.run_component_tasks();
        if let Some(batch) = self.core.commit() {
            for item in batch.items {
                match item {
                    MountItem::ModalConfig { id, config } => {
                        self.modal_animations.insert(id, config.animation);
                    }
                    MountItem::ViewProps { id, props } => {
                        self.props.insert(id, *props);
                    }
                    MountItem::AccessibilityLabel { id, label } => {
                        if let Some(props) = self.props.get_mut(&id) {
                            props.accessibility.label = label;
                        }
                    }
                    MountItem::Create { id, kind } => {
                        self.kinds.insert(id, kind);
                    }
                    MountItem::Insert { parent, child, .. } => {
                        self.parents.insert(child, parent);
                    }
                    MountItem::Delete { id } => {
                        self.deleted.push(id);
                        self.props.remove(&id);
                        self.kinds.remove(&id);
                        self.parents.remove(&id);
                    }
                    MountItem::Command {
                        command: Command::FileRequest { id, .. },
                        ..
                    } => self.requests.push_back(id),
                    _ => {}
                }
            }
        }
    }

    fn named(&self, name: &str) -> NodeId {
        *self
            .props
            .iter()
            .find(|(_, props)| {
                props.test_id.as_deref() == Some(name)
                    || props.accessibility.label.as_deref() == Some(name)
            })
            .unwrap_or_else(|| {
                panic!(
                    "missing rendered control {name}; controls: {:?}",
                    self.props
                        .values()
                        .filter_map(|p| p.accessibility.label.as_deref())
                        .collect::<Vec<_>>()
                )
            })
            .0
    }

    fn press(&mut self, name: &str) {
        let id = self.named(name);
        assert!(
            self.core
                .component_event(id, EventKind::Press, &EventPayload::None)
        );
        self.pump();
    }

    fn answer_without_waiting_for_metadata(&mut self, paths: Vec<PathBuf>) {
        let request = self.requests.pop_front().expect("native picker request");
        assert!(self.core.component_event(
            ROOT_ID,
            EventKind::FileRequest,
            &EventPayload::file_answer(request, paths)
        ));
        self.pump();
    }

    fn answer(&mut self, paths: Vec<PathBuf>) {
        self.answer_without_waiting_for_metadata(paths);
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.snapshot().busy {
            assert!(Instant::now() < deadline, "picker/metadata did not settle");
            std::thread::sleep(Duration::from_millis(5));
            self.pump();
        }
    }

    fn modal(&self) -> NodeId {
        let modals = self
            .kinds
            .iter()
            .filter(|(_, kind)| **kind == ViewKind::Modal)
            .map(|(id, _)| *id)
            .collect::<Vec<_>>();
        assert_eq!(
            modals.len(),
            1,
            "send flow must have a single persistent modal"
        );
        modals[0]
    }

    fn snapshot(&self) -> Snapshot {
        SNAPSHOT.with(|value| value.borrow().clone().unwrap())
    }

    fn scrolls_under(&self, root: NodeId) -> usize {
        self.kinds
            .iter()
            .filter(|(id, kind)| {
                if **kind != ViewKind::Scroll {
                    return false;
                }
                let mut current = **id;
                while let Some(parent) = self.parents.get(&current) {
                    if *parent == root {
                        return true;
                    }
                    current = *parent;
                }
                false
            })
            .count()
    }
}

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("dosend-picker-{}-{unique}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }
    fn file(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, b"Dosend test").unwrap();
        path
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn add_more_appends_and_preserves_existing_item_ids_and_recipient() {
    let fixture = Fixture::new();
    let first = fixture.file("first.txt");
    let second = fixture.file("second.txt");
    let mut rig = Rig::new();
    rig.press("Files");
    rig.answer(vec![first.clone()]);
    let initial = rig.snapshot();
    assert_eq!(initial.draft.items.len(), 1);
    let first_id = initial.draft.items[0].id;
    rig.press("Send to Redmi Note 13");
    let recipient = rig.snapshot().draft.selected_device;
    assert!(recipient.is_some());
    let panel = rig.named("send-confirmation");
    rig.deleted.clear();
    rig.press("send-add-more");
    // A native close request while the OS picker owns input must not cancel the draft.
    let modal = *rig
        .kinds
        .iter()
        .find(|(_, kind)| **kind == ViewKind::Modal)
        .unwrap()
        .0;
    rig.core
        .component_event(modal, EventKind::RequestClose, &EventPayload::None);
    rig.pump();
    assert_eq!(
        rig.snapshot().draft.items.len(),
        1,
        "picker focus/cancel events must preserve the existing draft"
    );
    assert_eq!(rig.snapshot().draft.items[0].id, first_id);
    rig.answer(vec![second]);
    let current = rig.snapshot();
    assert_eq!(
        current.draft.items.len(),
        2,
        "Add more must append to the draft"
    );
    assert_eq!(current.draft.items[0].id, first_id);
    assert_eq!(current.draft.selected_device, recipient);
    assert_eq!(current.flow, Some(SendFlowStep::RecipientSelection));
    assert_eq!(current.dialog, Some(DialogKind::Send));
    assert!(
        !rig.deleted.contains(&panel),
        "picker and metadata updates must not remount the dialog"
    );
}

#[test]
fn picker_round_trips_retain_the_modal_without_an_entrance_animation() {
    let fixture = Fixture::new();
    let mut rig = Rig::new();
    let modal = rig.modal();
    assert_eq!(rig.modal_animations[&modal], nsh_core::ModalAnimation::None);
    rig.deleted.clear();
    rig.press("Files");
    rig.answer(Vec::new());
    assert_eq!(rig.modal(), modal);
    assert_eq!(rig.snapshot().flow, Some(SendFlowStep::ContentSelection));
    rig.press("Files");
    rig.answer(vec![fixture.file("first.txt")]);
    assert_eq!(rig.modal(), modal);
    assert!(
        !rig.deleted.contains(&modal),
        "selection must update the existing modal"
    );
    rig.core
        .component_event(modal, EventKind::RequestClose, &EventPayload::None);
    rig.pump();
    assert_eq!(
        rig.snapshot().dialog,
        None,
        "normal cancellation must still close the flow"
    );
}

#[test]
fn repeated_add_more_cancel_and_duplicates_preserve_previous_files() {
    let fixture = Fixture::new();
    let first = fixture.file("first.txt");
    let second = fixture.file("second.txt");
    let third = fixture.file("third.txt");
    let mut rig = Rig::new();
    rig.press("Files");
    rig.answer(vec![first.clone()]);
    rig.press("Send to Redmi Note 13");
    let original = rig.snapshot().draft;
    rig.press("send-add-more");
    rig.answer(Vec::new());
    assert_eq!(
        rig.snapshot().draft,
        original,
        "picker cancellation must leave the draft untouched"
    );
    rig.press("send-add-more");
    rig.answer(vec![first, second]);
    assert_eq!(
        rig.snapshot().draft.items.len(),
        2,
        "skip only the newly selected duplicate"
    );
    assert_eq!(rig.snapshot().draft.items[0].id, original.items[0].id);
    rig.press("send-add-more");
    rig.answer(vec![third]);
    assert_eq!(rig.snapshot().draft.items.len(), 3);
    assert_eq!(
        rig.snapshot().draft.selected_device,
        original.selected_device
    );
    let before_reentry = rig.snapshot().draft;
    rig.press("Send files");
    assert_eq!(
        rig.snapshot().draft,
        before_reentry,
        "a repeated open action must not reset an active draft"
    );
}

#[test]
fn picker_answer_immediately_shows_selectable_recipients_without_waiting_for_metadata() {
    let fixture = Fixture::new();
    let mut rig = Rig::new();
    rig.press("Files");
    rig.answer_without_waiting_for_metadata(vec![fixture.file("immediate.txt")]);
    assert_eq!(rig.snapshot().flow, Some(SendFlowStep::RecipientSelection));
    assert_eq!(rig.snapshot().draft.items.len(), 1);
    let row = rig.named("Send to Redmi Note 13");
    assert!(!rig.props[&row].accessibility.state.disabled);
    rig.press("Send to Redmi Note 13");
    assert!(rig.snapshot().draft.selected_device.is_some());
}

#[test]
fn only_an_overflowing_file_list_is_scrollable() {
    let fixture = Fixture::new();
    let mut rig = Rig::new();
    rig.press("Files");
    rig.answer(vec![fixture.file("one.txt")]);
    assert_eq!(
        rig.scrolls_under(rig.named("send-confirmation")),
        0,
        "a small file list must not create a scroll view"
    );
    rig.press("send-add-more");
    rig.answer(
        (0..12)
            .map(|index| fixture.file(&format!("file-{index}.txt")))
            .collect(),
    );
    assert_eq!(rig.snapshot().draft.items.len(), 13);
    assert_eq!(
        rig.scrolls_under(rig.named("send-confirmation")),
        1,
        "only the overflowing file list may scroll"
    );
}
