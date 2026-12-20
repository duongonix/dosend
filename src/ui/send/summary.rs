use crate::domain::send::{PayloadKind, SendDraft};
use rust_i18n::t;

use super::components::draft_size;

pub(super) fn draft_summary(draft: &SendDraft, locale: &str) -> String {
    let mut files = 0;
    let mut folders = 0;
    let mut text_items = 0;
    for item in &draft.items {
        match item.kind {
            PayloadKind::Directory => folders += 1,
            PayloadKind::Text => text_items += 1,
            _ => files += 1,
        }
    }

    let mut parts = Vec::with_capacity(4);
    if files > 0 {
        let label = if files == 1 {
            t!("send.selected_one_file", locale = locale).to_string()
        } else {
            t!("send.selected_files_count", locale = locale, count = files).to_string()
        };
        parts.push(label);
    }
    if folders > 0 {
        let label = if folders == 1 {
            t!("send.selected_one_folder", locale = locale).to_string()
        } else {
            t!(
                "send.selected_folders_count",
                locale = locale,
                count = folders
            )
            .to_string()
        };
        parts.push(label);
    }
    if text_items > 0 {
        let label = if text_items == 1 {
            t!("send.selected_one_item", locale = locale).to_string()
        } else {
            t!(
                "send.selected_items_count",
                locale = locale,
                count = text_items
            )
            .to_string()
        };
        parts.push(label);
    }
    parts.push(draft_size(draft));
    parts.join(" • ")
}
