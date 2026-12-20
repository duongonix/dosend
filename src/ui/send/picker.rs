use super::*;

pub fn choose_paths(state: AppState, content_type: ContentType, return_step: SendFlowStep) {
    if state
        .request_state
        .with_untracked(crate::domain::request::RequestState::blocks_submission)
    {
        return;
    }
    if state.picker_open.get_untracked() {
        return;
    }
    state.picker_open.set(true);
    state.send_notice.set(None);
    state.send_busy.set(true);
    let generation = state.metadata_generation.get();
    spawn(async move {
        let answer = file_picker::pick(content_type).await;
        if state.metadata_generation.get() != generation {
            return;
        }
        state.picker_open.set(false);
        match answer {
            Ok(Some(file_picker::Selection::Paths(paths))) if !paths.is_empty() => {
                if state.metadata_generation.get() != generation {
                    return;
                }
                state
                    .send_draft
                    .update(|draft| draft.content_type = content_type);
                queue_paths(state, paths, content_type == ContentType::Folders);
            }
            Ok(Some(file_picker::Selection::Documents(items)))
                if content_type == ContentType::Folders && items.is_empty() =>
            {
                state
                    .send_busy
                    .set(state.send_draft.with(SendDraft::has_pending_metadata));
                state
                    .send_notice
                    .set(Some(t!("send.empty_folder").to_string()));
            }
            Ok(Some(file_picker::Selection::Documents(items))) => {
                state.send_draft.update(|draft| {
                    draft.content_type = content_type;
                    draft.append_documents(items);
                });
                state.send_busy.set(false);
                state.send_flow.set(Some(SendFlowStep::RecipientSelection));
            }
            Ok(Some(_)) | Ok(None) => {
                if state.metadata_generation.get() == generation {
                    state
                        .send_busy
                        .set(state.send_draft.with(SendDraft::has_pending_metadata));
                }
            }
            Err(_) => {
                if state.metadata_generation.get() != generation {
                    return;
                }
                state.send_busy.set(false);
                state.send_flow.set(Some(return_step));
                state
                    .send_notice
                    .set(Some(if content_type == ContentType::Folders {
                        t!("send.folder_read_failed").to_string()
                    } else {
                        t!("send.picker_failed").to_string()
                    }));
            }
        }
    });
}
