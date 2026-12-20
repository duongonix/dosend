mod action_state;
pub mod approved;
mod components;
mod confirmation;
mod content;
mod incoming;
mod p2p_button;
mod picker;
mod progress;
mod recipients;
mod summary;
mod text;

pub use picker::choose_paths;

#[cfg(test)]
mod picker_tests;
#[cfg(test)]
mod request_tests;
#[cfg(test)]
mod runtime_tests;

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use nsh_core::prelude::*;
use rust_i18n::t;

use crate::{
    app::{AppState, DialogKind, MetadataBatch, Page},
    domain::send::{
        ContentType, ItemId, MetadataState, PayloadSource, SelectedItem, SendDraft, SendFlowStep,
        TransferStatus,
    },
    services::{
        file_metadata::{self, ScanCandidate, ScanResult},
        file_picker,
    },
    ui::{
        icons::{Icon, icon},
        theme,
    },
};

pub fn desktop_layer(state: AppState) -> AnyElement {
    // One host stays mounted across steps and picker round-trips.
    nsh_base::dialog()
        .key("send-flow")
        .animation(nsh_core::ModalAnimation::None)
        .close_on_escape(false)
        .close_on_backdrop_press(false)
        .label(t!("send.content_title").to_string())
        .on_cancel(move || {
            if !state.picker_open.get_untracked() {
                close_flow(state);
            }
        })
        .child(dynamic(move || match state.send_flow.get() {
            Some(SendFlowStep::ContentSelection) => content::desktop_dialog(state),
            Some(SendFlowStep::TextComposition) => text::desktop_dialog(state),
            Some(SendFlowStep::RecipientSelection) => recipients::desktop_dialog(state),
            _ => view().into_element(),
        }))
        .into_element()
}

pub fn mobile_flow(state: AppState) -> AnyElement {
    let has_approved = computed(move || state.approved_transfer.with(|s| s.is_some()));
    dynamic(move || match state.send_flow.get() {
        Some(SendFlowStep::ContentSelection) => content::mobile_screen(state),
        Some(SendFlowStep::TextComposition) => text::mobile_screen(state),
        Some(SendFlowStep::RecipientSelection) => recipients::mobile_screen(state),
        Some(SendFlowStep::Transferring | SendFlowStep::Completed) => {
            if has_approved.get() {
                approved::screen(state)
            } else {
                progress::mobile_screen(state)
            }
        }
        Some(SendFlowStep::IncomingTransfer) => incoming::mobile_screen(state),
        None => view().into_element(),
    })
    .into_element()
}

pub fn open_flow(state: AppState) {
    if state.has_active_accepted_transfer() {
        state.transfer_details_open.set(true);
        state.page.set(Page::Transfers);
        if cfg!(any(target_os = "android", target_os = "ios")) {
            state.send_flow.set(Some(SendFlowStep::Transferring));
        }
        return;
    }
    if state.send_flow.get_untracked().is_some() {
        return;
    }
    cancel_metadata(state);
    state.approved_transfer.set(None);
    state.request_state.set(Default::default());
    state.request_attempt.set(None);
    state.request_visible.set(false);
    let selected_device = state.selected_device.get();
    state.send_draft.set(SendDraft {
        selected_device,
        ..SendDraft::default()
    });
    state.send_notice.set(None);
    state.text_payload.set(String::new());
    state.send_busy.set(false);
    state.send_flow.set(Some(SendFlowStep::ContentSelection));
    state
        .dialog
        .set(if cfg!(any(target_os = "android", target_os = "ios")) {
            None
        } else {
            Some(DialogKind::Send)
        });
}

pub fn open_flow_for_device(state: AppState, device_id: uuid::Uuid) {
    open_flow(state);
    state
        .send_draft
        .update(|draft| draft.selected_device = Some(device_id));
    state.selected_device.set(Some(device_id));
}

pub fn desktop_transfer_card(state: AppState) -> AnyElement {
    let has_approved = computed(move || state.approved_transfer.with(|s| s.is_some()));
    dynamic(move || {
        if has_approved.get() {
            approved::screen(state)
        } else {
            progress::desktop_transfer_card(state)
        }
    })
    .into_element()
}

pub fn open_receive(state: AppState) {
    state.send_notice.set(None);
    if cfg!(any(target_os = "android", target_os = "ios")) {
        state.send_flow.set(Some(SendFlowStep::IncomingTransfer));
    } else {
        state.dialog.set(Some(DialogKind::Receive));
    }
}

pub fn close_flow(state: AppState) {
    crate::app::requests::cancel_local(state);
    cancel_metadata(state);
    state.picker_open.set(false);
    state.send_flow.set(None);
    state.dialog.set(None);
    state.send_notice.set(None);
    state.send_busy.set(false);
    state.send_drop_active.set(false);
    state.text_payload.set(String::new());
    state.send_draft.set(SendDraft::default());
}

pub fn cancel_metadata(state: AppState) {
    state
        .metadata_generation
        .update(|generation| *generation = generation.wrapping_add(1));
    let tokens = state.metadata_cancellations.get();
    for token in tokens.values() {
        token.store(true, Ordering::Relaxed);
    }
    state.metadata_cancellations.set(Default::default());
    state.metadata_command.set(Vec::new());
}

pub fn begin_content_selection(state: AppState, content_type: ContentType) {
    state
        .send_draft
        .update(|draft| draft.content_type = content_type);
    state.send_notice.set(None);
    if content_type == ContentType::Text {
        state.text_payload.set(String::new());
        state.send_flow.set(Some(SendFlowStep::TextComposition));
    } else {
        choose_paths(state, content_type, SendFlowStep::ContentSelection);
    }
}

pub fn add_text(state: AppState) {
    let value = state.text_payload.get();
    if value.trim().is_empty() {
        state
            .send_notice
            .set(Some(t!("send.enter_text_first").to_string()));
        return;
    }
    cancel_metadata(state);
    state.send_draft.update(|draft| {
        draft.clear_items();
        draft.add_text(value);
    });
    state.send_notice.set(None);
    state.send_flow.set(Some(SendFlowStep::RecipientSelection));
}

fn queue_paths(state: AppState, paths: Vec<PathBuf>, folder_picker: bool) {
    if paths.is_empty() {
        state.send_busy.set(false);
        return;
    }
    let generation = state.metadata_generation.get();
    let existing_paths = state.send_draft.get().path_sources();
    let pending: Vec<_> = paths
        .into_iter()
        .map(|path| SelectedItem::pending_path(path, folder_picker))
        .collect();
    let item_ids: Vec<ItemId> = pending.iter().map(|item| item.id).collect();
    let candidates: Vec<ScanCandidate> = pending
        .iter()
        .filter_map(|item| {
            let PayloadSource::LocalPath(path) = &item.source else {
                return None;
            };
            let cancellation = Arc::new(AtomicBool::new(false));
            Some(ScanCandidate {
                id: item.id,
                path: path.clone(),
                cancelled: cancellation,
            })
        })
        .collect();
    state.metadata_cancellations.update(|tokens| {
        for candidate in &candidates {
            tokens.insert(candidate.id, candidate.cancelled.clone());
        }
    });
    state.send_draft.update(|draft| draft.items.extend(pending));
    state.send_busy.set(true);
    // The picker task belongs to ContentSelection; enqueue before changing screens.
    state.metadata_command.update(|batches| {
        batches.push(MetadataBatch {
            generation,
            item_ids,
            candidates,
            existing_paths,
        });
    });
    state.send_flow.set(Some(SendFlowStep::RecipientSelection));
}

/// Install once under the application root, before mounting send-flow views.
pub fn install_metadata_dispatcher(state: AppState) {
    let app_owner = Owner::current();
    effect(move || {
        let batches = state.metadata_command.get();
        if batches.is_empty() {
            return;
        }
        state.metadata_command.set(Vec::new());
        // Draining the queue reruns this effect and cleans up its tasks.
        // App owns both tasks, so neither the rerun nor navigation cancels them.
        app_owner.run(|| {
            for batch in batches {
                start_metadata_batch(state, batch);
            }
        });
    });
}

fn start_metadata_batch(state: AppState, batch: MetadataBatch) {
    let MetadataBatch {
        generation,
        item_ids,
        candidates,
        existing_paths,
    } = batch;
    let timeout_ids = item_ids.clone();
    let cancellation_tokens: Vec<_> = candidates
        .iter()
        .map(|candidate| candidate.cancelled.clone())
        .collect();
    let scan_finished = Arc::new(AtomicBool::new(false));
    let timeout_finished = scan_finished.clone();
    let completion = scan_finished;
    spawn(async move {
        let result = nsh_core::element::blocking(move || {
            file_metadata::inspect_candidates(candidates, existing_paths)
        })
        .await
        .map_err(|_| ());
        if !completion.swap(true, Ordering::AcqRel) {
            finish_metadata_scan(state, generation, item_ids, result);
        }
    });
    spawn(async move {
        timer(Duration::from_secs(30)).await;
        if timeout_finished.swap(true, Ordering::AcqRel) {
            return;
        }
        for token in cancellation_tokens {
            token.store(true, Ordering::Relaxed);
        }
        finish_metadata_scan(state, generation, timeout_ids, Err(()));
    });
}

pub fn finish_metadata_scan(
    state: AppState,
    generation: u64,
    item_ids: Vec<ItemId>,
    results: Result<Vec<ScanResult>, ()>,
) {
    if state.metadata_generation.get() != generation {
        return;
    }
    let mut duplicates = 0usize;
    let mut failures = 0usize;
    match results {
        Ok(results) => state.send_draft.update(|draft| {
            for result in results {
                if result.cancelled {
                    draft.remove_item(result.id);
                } else if result.duplicate {
                    draft.remove_item(result.id);
                    duplicates += 1;
                } else if let Some(metadata) = result.metadata
                    && let Some(item) = draft.items.iter_mut().find(|item| item.id == result.id)
                {
                    if matches!(metadata.state, MetadataState::Failed(_)) {
                        failures += 1;
                    }
                    file_metadata::apply_metadata(item, metadata);
                }
            }
        }),
        Err(()) => state.send_draft.update(|draft| {
            for id in &item_ids {
                if let Some(item) = draft.items.iter_mut().find(|item| item.id == *id) {
                    item.metadata_state =
                        MetadataState::Failed(t!("files.read_failed").to_string());
                    failures += 1;
                }
            }
        }),
    }
    state.metadata_cancellations.update(|tokens| {
        for id in item_ids {
            tokens.remove(&id);
        }
    });
    state
        .send_busy
        .set(state.send_draft.get().has_pending_metadata());
    let notice = if failures > 0 {
        Some(t!("send.some_items_failed").to_string())
    } else if duplicates > 0 {
        Some(t!("send.duplicates_skipped").to_string())
    } else {
        state.send_notice.get()
    };
    state.send_notice.set(notice);
}

pub fn remove_item(state: AppState, id: ItemId) {
    if state
        .request_state
        .with_untracked(crate::domain::request::RequestState::blocks_submission)
    {
        return;
    }
    state.metadata_cancellations.update(|tokens| {
        if let Some(token) = tokens.remove(&id) {
            token.store(true, Ordering::Relaxed);
        }
    });
    state.send_draft.update(|draft| {
        draft.remove_item(id);
    });
    state
        .send_busy
        .set(state.send_draft.with(SendDraft::has_pending_metadata));
}

pub fn handle_drop(state: AppState, uris: &[String]) {
    state.send_drop_active.set(false);
    let paths = paths_from_uris(uris);
    if paths.is_empty() {
        if state.send_flow.get().is_none() {
            open_flow(state);
        }
        state
            .send_notice
            .set(Some(t!("send.drop_local_only").to_string()));
        return;
    }
    if state.send_flow.get().is_none() {
        open_flow(state);
        state.send_flow.set(Some(SendFlowStep::RecipientSelection));
    }
    state
        .send_draft
        .update(|draft| draft.content_type = ContentType::Files);
    if paths.len() < uris.len() {
        state
            .send_notice
            .set(Some(t!("send.non_local_dropped_skipped").to_string()));
    }
    queue_paths(state, paths, false);
}

fn paths_from_uris(uris: &[String]) -> Vec<PathBuf> {
    uris.iter()
        .filter_map(|uri| url::Url::parse(uri).ok()?.to_file_path().ok())
        .collect()
}

pub fn desktop_drop_overlay(state: AppState) -> AnyElement {
    when(
        move || state.send_drop_active.get() && state.send_flow.get().is_none(),
        move || {
            view()
                .absolute()
                .inset_0()
                .z_index(25)
                .m(px(22.0))
                .items_center()
                .justify_center()
                .rounded(px(20.0))
                .bg(rgb(0x191919).opacity(0.96))
                .border(px(2.0))
                .border_color(theme::color(theme::PRIMARY_LIGHT))
                .gap_3()
                .child(icon(Icon::Upload, 40.0, theme::CYAN))
                .child(
                    text(t!("send.drop_files_to_send").to_string())
                        .text_size(px(22.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(theme::TEXT)),
                )
                .into_element()
        },
    )
    .into_element()
}

pub fn start_transfer(state: AppState) {
    crate::app::requests::submit(state);
}

pub fn toggle_transfer(state: AppState) {
    state.active_transfer.update(|session| {
        if let Some(session) = session {
            session.status = match session.status {
                TransferStatus::Paused => TransferStatus::Transferring,
                TransferStatus::Transferring => TransferStatus::Paused,
                status => status,
            };
        }
    });
}

pub fn cancel_transfer(state: AppState) {
    state.active_transfer.update(|session| {
        if let Some(session) = session {
            session.status = TransferStatus::Cancelled;
        }
    });
    if cfg!(any(target_os = "android", target_os = "ios")) {
        state.send_flow.set(Some(SendFlowStep::Completed));
    }
}

pub fn back_to_content(state: AppState) {
    if state
        .request_state
        .with_untracked(crate::domain::request::RequestState::blocks_submission)
    {
        return;
    }
    state.send_notice.set(None);
    state.send_flow.set(Some(SendFlowStep::ContentSelection));
}

pub fn finish_mobile_flow(state: AppState) {
    state.transfer_details_open.set(false);
    state.send_flow.set(None);
    state.dialog.set(None);
    state.page.set(Page::Transfers);
}

pub fn apply_text_to_draft(state: AppState) {
    add_text(state);
}

pub fn incoming_preview_action(state: AppState, accept: bool) {
    state.send_notice.set(Some(if accept {
        t!("incoming.no_live_sender").to_string()
    } else {
        t!("incoming.declined").to_string()
    }));
}

#[cfg(test)]
mod tests {
    use super::paths_from_uris;

    #[test]
    fn decodes_local_file_uris_with_spaces_and_unicode_names() {
        let path = std::env::temp_dir()
            .join("Dosend Drop Test")
            .join("ảnh gửi.txt");
        let uri = url::Url::from_file_path(&path)
            .expect("absolute test path should become a file URI")
            .to_string();

        assert_eq!(paths_from_uris(&[uri]), vec![path]);
    }

    #[test]
    fn ignores_non_file_and_malformed_drop_uris() {
        let uris = [
            "https://example.test/file.txt".to_owned(),
            "not a url".to_owned(),
        ];

        assert!(paths_from_uris(&uris).is_empty());
    }
}
