//! Work planning for bounded small-file batches.
use crate::domain::request::RequestItem;

pub(crate) const SMALL_FILE_BYTES: u64 = 256 * 1024;
pub(crate) const MAX_BATCH_FILES: usize = 128;
pub(crate) const TARGET_BATCH_BYTES: u64 = 8 * 1024 * 1024;
pub(crate) const MAX_BATCH_BYTES: u64 = 16 * 1024 * 1024;

pub(crate) fn plan(items: &[RequestItem]) -> Vec<Vec<u64>> {
    let mut work = Vec::new();
    let mut batch = Vec::new();
    let mut bytes = 0_u64;
    for item in items {
        let size = item.size_bytes.unwrap_or(u64::MAX);
        let eligible = item.kind != "directory" && size <= SMALL_FILE_BYTES;
        if !eligible {
            flush(&mut batch, &mut bytes, &mut work);
            work.push(vec![item.id]);
            continue;
        }
        let next_bytes = bytes.checked_add(size);
        if !batch.is_empty()
            && (batch.len() == MAX_BATCH_FILES
                || next_bytes.is_none_or(|value| value > TARGET_BATCH_BYTES)
                || next_bytes.is_none_or(|value| value > MAX_BATCH_BYTES))
        {
            flush(&mut batch, &mut bytes, &mut work);
        }
        batch.push(item.id);
        bytes = bytes.saturating_add(size);
    }
    flush(&mut batch, &mut bytes, &mut work);
    work
}

fn flush(batch: &mut Vec<u64>, bytes: &mut u64, work: &mut Vec<Vec<u64>>) {
    if !batch.is_empty() {
        work.push(std::mem::take(batch));
        *bytes = 0;
    }
}

#[cfg(test)]
mod tests {
    use crate::domain::request::RequestItem;

    use super::{MAX_BATCH_FILES, SMALL_FILE_BYTES, plan};

    fn item(id: u64, size: Option<u64>, kind: &str) -> RequestItem {
        RequestItem {
            id,
            name: format!("file-{id}.bin"),
            kind: kind.to_owned(),
            size_bytes: size,
            mime_type: None,
        }
    }

    #[test]
    fn batches_only_small_known_files_and_keeps_large_files_separate() {
        let items = vec![
            item(1, Some(1024), "file"),
            item(2, Some(SMALL_FILE_BYTES), "file"),
            item(3, Some(SMALL_FILE_BYTES + 1), "file"),
            item(4, Some(32), "directory"),
            item(5, None, "file"),
            item(6, Some(64), "file"),
        ];
        assert_eq!(
            plan(&items),
            vec![vec![1, 2], vec![3], vec![4], vec![5], vec![6]]
        );
    }

    #[test]
    fn caps_batch_count_and_preserves_every_item_once() {
        let items = (1..=MAX_BATCH_FILES as u64 + 2)
            .map(|id| item(id, Some(1), "file"))
            .collect::<Vec<_>>();
        let work = plan(&items);
        assert_eq!(work[0].len(), MAX_BATCH_FILES);
        assert_eq!(work[1], vec![129, 130]);
        let mut ids = work.into_iter().flatten().collect::<Vec<_>>();
        ids.sort_unstable();
        assert_eq!(ids, (1..=130).collect::<Vec<_>>());
    }
}
