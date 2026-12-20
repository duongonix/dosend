use crate::domain::{
    FileKind, HistoryRecord, TransferDirection, TransferResult,
    request::TransferRequest,
    transfer::{Progress, Status},
};
use nsh_core::storage::Storage;
use std::cmp::Reverse;

const HISTORY_KEY: &str = "dosend.transfer_history.v1";
const MAX_HISTORY_RECORDS: usize = 256;

pub fn load() -> Vec<HistoryRecord> {
    let mut records = Storage::get_item(HISTORY_KEY)
        .and_then(|value| serde_json::from_str::<Vec<HistoryRecord>>(&value).ok())
        .unwrap_or_default();
    records.sort_by_key(|record| Reverse(record.timestamp_ms));
    records.truncate(MAX_HISTORY_RECORDS);
    records
}

pub fn save(records: &[HistoryRecord]) {
    if let Ok(value) = serde_json::to_string(records) {
        let _ = Storage::set_item(HISTORY_KEY, value);
    }
}

pub fn records_for_transfer(
    request: &TransferRequest,
    peer: String,
    direction: TransferDirection,
    progress: &Progress,
    timestamp_ms: i64,
) -> Vec<HistoryRecord> {
    request
        .items
        .iter()
        .map(|item| {
            let file = progress.files.get(&item.id);
            let result = match file.map(|file| file.status) {
                Some(Status::Completed) => TransferResult::Completed,
                Some(Status::Cancelled) => TransferResult::Cancelled,
                Some(Status::Failed) => TransferResult::Failed,
                _ if progress.status == Status::Cancelled => TransferResult::Cancelled,
                _ => TransferResult::Failed,
            };
            HistoryRecord {
                request_id: request.request_id,
                file_id: item.id,
                filename: item.name.clone(),
                peer: peer.clone(),
                direction,
                size_bytes: item.size_bytes.or_else(|| file.map(|file| file.bytes)),
                timestamp_ms,
                kind: file_kind(&item.name, &item.kind),
                result,
            }
        })
        .collect()
}

pub fn upsert(records: &mut Vec<HistoryRecord>, incoming: Vec<HistoryRecord>) {
    for record in incoming {
        records.retain(|existing| {
            existing.request_id != record.request_id || existing.file_id != record.file_id
        });
        records.push(record);
    }
    records.sort_by_key(|record| Reverse(record.timestamp_ms));
    records.truncate(MAX_HISTORY_RECORDS);
}

fn file_kind(name: &str, kind: &str) -> FileKind {
    match kind {
        "archive" | "directory" => FileKind::Archive,
        "image" => FileKind::Image,
        "video" => FileKind::Video,
        _ if name
            .rsplit('.')
            .next()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf")) =>
        {
            FileKind::Pdf
        }
        _ => FileKind::Document,
    }
}
