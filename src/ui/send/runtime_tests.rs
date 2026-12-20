//! Exercises the real NSH effect, task executor and filesystem worker together.

use std::{
    cell::RefCell,
    fs,
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use nsh_core::{ApproxTextEngine, Core, element::Root, prelude::*};

use crate::{
    app::AppState,
    domain::send::{MetadataState, SendDraft, SendFlowStep},
};

thread_local! {
    static INPUTS: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
    static SNAPSHOT: RefCell<Option<(SendDraft, bool)>> = const { RefCell::new(None) };
}

#[component]
fn MetadataHarness() -> impl IntoElement {
    let state = AppState::new();
    super::install_metadata_dispatcher(state);
    state.send_flow.set(Some(SendFlowStep::ContentSelection));
    effect(move || {
        let snapshot = (state.send_draft.get(), state.send_busy.get());
        SNAPSHOT.with(|value| *value.borrow_mut() = Some(snapshot));
    });
    dynamic(move || {
        if state.send_flow.get() == Some(SendFlowStep::ContentSelection) {
            // This task's owner is disposed by queue_paths' screen transition.
            spawn(async move {
                let paths = INPUTS.with(|value| value.borrow().clone());
                super::queue_paths(state, paths, false);
            });
        }
        view().into_element()
    })
}

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "dosend-metadata-runtime-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scan_through_runtime(paths: Vec<PathBuf>) -> SendDraft {
    INPUTS.with(|value| *value.borrow_mut() = paths);
    SNAPSHOT.with(|value| *value.borrow_mut() = None);

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .build()
        .unwrap();
    let mut core = Core::new(
        ApproxTextEngine,
        nsh_core::Size {
            width: nsh_core::Points(800.0),
            height: nsh_core::Points(600.0),
        },
    );
    core.set_task_runtime(runtime.handle().clone());
    core.mount_root(&Root::of::<MetadataHarness>());
    core.commit();

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        core.run_component_tasks();
        core.commit();
        let snapshot = SNAPSHOT.with(|value| value.borrow().clone());
        if let Some((draft, busy)) = snapshot
            && !draft.items.is_empty()
            && !draft.has_pending_metadata()
        {
            assert!(!busy, "metadata completion must clear the busy state");
            return draft;
        }
        assert!(
            Instant::now() < deadline,
            "metadata stayed Pending after its dispatch effect reran and picker owner was disposed"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn file_scan_survives_dispatch_rerun_and_picker_disposal() {
    let fixture = Fixture::new();
    let path = fixture.0.join("file.txt");
    fs::write(&path, vec![b'x'; 1536]).unwrap();

    let draft = scan_through_runtime(vec![path.clone()]);
    assert_eq!(draft.items.len(), 1);
    assert_eq!(draft.items[0].size_bytes, Some(1536));
    assert_eq!(draft.items[0].metadata_state, MetadataState::Ready);
    assert_eq!(fs::metadata(path).unwrap().len(), 1536);
}

#[test]
fn folder_scan_survives_dispatch_rerun_and_picker_disposal() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.0.join("nested")).unwrap();
    fs::write(fixture.0.join("one.txt"), vec![b'a'; 1024]).unwrap();
    fs::write(fixture.0.join("nested/two.txt"), vec![b'b'; 2048]).unwrap();

    let draft = scan_through_runtime(vec![fixture.0.clone()]);
    assert_eq!(draft.items.len(), 1);
    assert_eq!(draft.items[0].size_bytes, Some(3072));
    assert_eq!(draft.items[0].metadata_state, MetadataState::Ready);
}

#[test]
fn missing_file_reaches_a_terminal_error_through_runtime() {
    let fixture = Fixture::new();

    let draft = scan_through_runtime(vec![fixture.0.join("missing.txt")]);
    assert_eq!(draft.items.len(), 1);
    assert!(matches!(
        draft.items[0].metadata_state,
        MetadataState::Failed(_)
    ));
    assert_eq!(draft.items[0].size_bytes, None);
}
