use nsh_core::{ApproxTextEngine, Core, element::Root, prelude::*};
use std::{
    cell::RefCell,
    panic::{AssertUnwindSafe, catch_unwind},
};

type TestResult = Result<(), Box<dyn std::any::Any + Send>>;
thread_local! {
    static CHECK: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    static RESULT: RefCell<Option<TestResult>> = const { RefCell::new(None) };
}

#[component]
fn StateHarness() -> impl IntoElement {
    let result = catch_unwind(AssertUnwindSafe(|| {
        CHECK.with(|check| check.borrow_mut().take().unwrap())();
    }));
    RESULT.with(|value| *value.borrow_mut() = Some(result));
    view()
}

fn run_in_app(check: impl FnOnce() + 'static) {
    CHECK.with(|value| *value.borrow_mut() = Some(Box::new(check)));
    RESULT.with(|value| *value.borrow_mut() = None);
    let mut core = Core::new(
        ApproxTextEngine,
        nsh_core::Size {
            width: nsh_core::Points(800.0),
            height: nsh_core::Points(600.0),
        },
    );
    core.mount_root(&Root::of::<StateHarness>());
    core.commit();
    let result = RESULT
        .with(|value| value.borrow_mut().take())
        .expect("test component mounted");
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}
use super::items::send_label;
use crate::{
    app::AppState,
    domain::send::{MetadataState, PayloadKind, SelectedItem, SendDraft},
    services::discovery::DiscoveryStatus,
};

#[test]
fn send_button_label_is_generic_across_item_kinds() {
    for (locale, expected) in [("en", ["Send"; 5]), ("vi", ["Gửi"; 5])] {
        let mut draft = SendDraft::default();
        draft.items.push(SelectedItem::text(
            "Nội dung không bị dịch · 文件".to_owned(),
        ));
        assert_eq!(send_label(&draft, locale), expected[0]);
        assert_eq!(
            draft.items[0].source,
            crate::domain::send::PayloadSource::Text("Nội dung không bị dịch · 文件".to_owned())
        );
        draft.items[0].kind = PayloadKind::Directory;
        assert_eq!(send_label(&draft, locale), expected[1]);
        draft.items.push(draft.items[0].clone());
        assert_eq!(send_label(&draft, locale), expected[2]);
        draft.items.push(SelectedItem::text("Note".to_owned()));
        assert_eq!(send_label(&draft, locale), expected[3]);
        draft.items.truncate(1);
        draft.items[0].kind = PayloadKind::Image;
        assert_eq!(send_label(&draft, locale), expected[4]);
    }
}

#[test]
fn device_reordering_and_disconnect_do_not_retarget_the_draft() {
    run_in_app(|| {
        let state = AppState::new();
        state
            .network_status
            .set(crate::app::NetworkServiceStatus::Running);
        let selected = state.discovery.with(|snapshot| snapshot.devices[0].id);
        state.send_draft.update(|draft| {
            draft.items.push(SelectedItem::text("Test".to_owned()));
            draft.selected_device = Some(selected);
        });
        assert!(state.can_send());
        state
            .discovery
            .update(|snapshot| snapshot.devices.reverse());
        assert_eq!(state.send_draft.get().selected_device, Some(selected));
        assert!(state.can_send());
        state.discovery.update(|snapshot| {
            snapshot
                .devices
                .iter_mut()
                .find(|device| device.id == selected)
                .unwrap()
                .available = false;
        });
        assert!(!state.can_send());
        assert_eq!(state.send_draft.get().selected_device, Some(selected));
        assert_eq!(state.send_draft.get().items.len(), 1);
        state.discovery.update(|snapshot| snapshot.devices.clear());
        assert!(!state.can_send());
    });
}

#[test]
fn rescan_keeps_verified_recipient_selectable_but_failure_blocks_send() {
    run_in_app(|| {
        let state = AppState::new();
        state
            .network_status
            .set(crate::app::NetworkServiceStatus::Running);
        let selected = state.discovery.with(|snapshot| snapshot.devices[0].id);
        state.send_draft.update(|draft| {
            draft.items.push(SelectedItem::text("Test".to_owned()));
            draft.selected_device = Some(selected);
        });
        state
            .discovery
            .update(|snapshot| snapshot.status = DiscoveryStatus::Searching);
        state
            .send_draft
            .update(|draft| draft.selected_device = None);
        crate::app::requests::select_recipient(state, selected);
        assert_eq!(state.send_draft.get().selected_device, Some(selected));
        assert!(state.can_send());
        state
            .discovery
            .update(|snapshot| snapshot.status = DiscoveryStatus::Failed("test".into()));
        assert!(!state.can_send());
        assert_eq!(state.send_draft.get().items.len(), 1);
    });
}

#[test]
fn removing_last_pending_item_enables_remaining_readable_items_immediately() {
    run_in_app(|| {
        let state = AppState::new();
        state
            .network_status
            .set(crate::app::NetworkServiceStatus::Running);
        let mut pending = SelectedItem::text("Pending".to_owned());
        pending.metadata_state = MetadataState::Pending;
        let id = pending.id;
        state.send_draft.update(|draft| {
            draft.items = vec![SelectedItem::text("Ready".to_owned()), pending];
            draft.selected_device = Some(state.discovery.get().devices[0].id);
        });
        state.send_busy.set(true);
        assert!(!state.can_send());
        crate::ui::send::remove_item(state, id);
        assert!(!state.send_busy.get());
        assert!(state.can_send());
        assert_eq!(state.send_draft.get().items.len(), 1);
    });
}
