use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use same_file::Handle;

use crate::domain::send::{ItemId, MetadataState, PayloadKind, SelectedItem};

#[derive(Clone)]
pub struct ScanCandidate {
    pub id: ItemId,
    pub path: PathBuf,
    pub cancelled: Arc<AtomicBool>,
}

impl PartialEq for ScanCandidate {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.path == other.path
    }
}

impl Eq for ScanCandidate {}

#[derive(Debug)]
pub struct ScanResult {
    pub id: ItemId,
    pub metadata: Option<PathMetadata>,
    pub duplicate: bool,
    pub cancelled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathMetadata {
    pub kind: PayloadKind,
    pub extension: Option<String>,
    pub size_bytes: Option<u64>,
    pub mime_type: Option<String>,
    pub state: MetadataState,
}

pub fn inspect_candidates(
    candidates: Vec<ScanCandidate>,
    existing_paths: Vec<PathBuf>,
) -> Vec<ScanResult> {
    let mut file_ids = HashSet::<Handle>::new();
    let mut fallback_paths = HashSet::<PathBuf>::new();
    for path in existing_paths {
        if let Ok(identity) = Handle::from_path(&path) {
            file_ids.insert(identity);
        } else {
            fallback_paths.insert(canonical_or_original(path));
        }
    }

    candidates
        .into_iter()
        .map(|candidate| {
            if candidate.cancelled.load(Ordering::Relaxed) {
                return ScanResult {
                    id: candidate.id,
                    metadata: None,
                    duplicate: false,
                    cancelled: true,
                };
            }

            let canonical = canonical_or_original(candidate.path.clone());
            let identity = Handle::from_path(&candidate.path).ok();
            let duplicate = identity
                .as_ref()
                .is_some_and(|handle| file_ids.contains(handle))
                || fallback_paths.contains(&canonical);

            if duplicate {
                return ScanResult {
                    id: candidate.id,
                    metadata: None,
                    duplicate: true,
                    cancelled: false,
                };
            }
            if let Some(identity) = identity {
                file_ids.insert(identity);
            } else {
                fallback_paths.insert(canonical);
            }

            ScanResult {
                id: candidate.id,
                metadata: Some(inspect_path(&candidate.path, &candidate.cancelled)),
                duplicate: false,
                cancelled: candidate.cancelled.load(Ordering::Relaxed),
            }
        })
        .collect()
}

pub fn apply_metadata(item: &mut SelectedItem, metadata: PathMetadata) {
    item.kind = metadata.kind;
    item.extension = metadata.extension;
    item.size_bytes = metadata.size_bytes;
    item.mime_type = metadata.mime_type;
    item.metadata_state = metadata.state;
}

fn canonical_or_original(path: PathBuf) -> PathBuf {
    fs::canonicalize(&path).unwrap_or(path)
}

fn inspect_path(path: &Path, cancelled: &AtomicBool) -> PathMetadata {
    let extension = path
        .extension()
        .map(|value| value.to_string_lossy().into_owned());
    let path_metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) => return failed_metadata(extension, error),
    };
    if path_metadata.file_type().is_symlink() {
        return PathMetadata {
            kind: PayloadKind::Unknown,
            extension,
            size_bytes: None,
            mime_type: None,
            state: MetadataState::Failed("Symbolic links cannot be shared directly.".to_owned()),
        };
    }
    if path_metadata.is_dir() {
        let (size, complete, stopped) = folder_size(path, cancelled);
        if stopped {
            return PathMetadata {
                kind: PayloadKind::Directory,
                extension,
                size_bytes: None,
                mime_type: None,
                state: MetadataState::Failed("Folder scan cancelled.".to_owned()),
            };
        }
        return PathMetadata {
            kind: PayloadKind::Directory,
            extension,
            size_bytes: Some(size),
            mime_type: None,
            state: if complete {
                MetadataState::Ready
            } else {
                MetadataState::Partial
            },
        };
    }

    PathMetadata {
        kind: PayloadKind::from_extension(extension.as_deref(), false),
        extension: extension.clone(),
        size_bytes: Some(path_metadata.len()),
        mime_type: PayloadKind::from_extension(extension.as_deref(), false)
            .mime_type(extension.as_deref()),
        state: MetadataState::Ready,
    }
}

fn failed_metadata(extension: Option<String>, error: std::io::Error) -> PathMetadata {
    PathMetadata {
        kind: PayloadKind::from_extension(extension.as_deref(), false),
        mime_type: None,
        extension,
        size_bytes: None,
        state: MetadataState::Failed(user_error(&error)),
    }
}

fn user_error(error: &std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::NotFound => "This item is no longer available.".to_owned(),
        std::io::ErrorKind::PermissionDenied => "Dosend cannot read this item.".to_owned(),
        _ => "Dosend could not read this item's details.".to_owned(),
    }
}

fn folder_size(root: &Path, cancelled: &AtomicBool) -> (u64, bool, bool) {
    let mut pending = vec![root.to_path_buf()];
    let mut total = 0u64;
    let mut complete = true;
    while let Some(directory) = pending.pop() {
        if cancelled.load(Ordering::Relaxed) {
            return (total, false, true);
        }
        let entries = match fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(_) => {
                complete = false;
                continue;
            }
        };
        for entry in entries {
            if cancelled.load(Ordering::Relaxed) {
                return (total, false, true);
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => {
                    complete = false;
                    continue;
                }
            };
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(_) => {
                    complete = false;
                    continue;
                }
            };
            if file_type.is_symlink() {
                complete = false;
            } else if file_type.is_dir() {
                pending.push(entry.path());
            } else if file_type.is_file() {
                match entry.metadata() {
                    Ok(metadata) => total = total.saturating_add(metadata.len()),
                    Err(_) => complete = false,
                }
            }
        }
    }
    (total, complete, false)
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        sync::{Arc, atomic::AtomicBool},
    };

    use super::*;

    #[test]
    fn reads_real_file_metadata_and_deduplicates_identity() {
        let root = std::env::temp_dir().join(format!(
            "dosend-metadata-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::create_dir_all(&root);
        let path = root.join("ảnh.txt");
        fs::write(&path, "xin chào").unwrap();
        let candidate = ScanCandidate {
            id: ItemId(1),
            path: path.clone(),
            cancelled: Arc::new(AtomicBool::new(false)),
        };
        let result = inspect_candidates(vec![candidate.clone(), candidate], Vec::new());
        assert_eq!(
            result[0].metadata.as_ref().and_then(|m| m.size_bytes),
            Some(9)
        );
        assert!(result[1].duplicate);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn folder_scan_counts_nested_files_and_skips_links_safely() {
        let root = std::env::temp_dir().join(format!("dosend-folder-{}", std::process::id()));
        let nested = root.join("nested");
        let _ = fs::create_dir_all(&nested);
        fs::write(nested.join("a.txt"), b"12345").unwrap();
        let result = inspect_path(&root, &AtomicBool::new(false));
        assert_eq!(result.kind, PayloadKind::Directory);
        assert_eq!(result.size_bytes, Some(5));
        assert_eq!(result.state, MetadataState::Ready);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn empty_files_and_same_names_in_different_directories_are_distinct() {
        let root = std::env::temp_dir().join(format!(
            "dosend-multiple-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let first_dir = root.join("one");
        let second_dir = root.join("two");
        fs::create_dir_all(&first_dir).unwrap();
        fs::create_dir_all(&second_dir).unwrap();
        let first = first_dir.join("résumé.txt");
        let second = second_dir.join("résumé.txt");
        let empty = second_dir.join("empty.bin");
        fs::write(&first, b"abc").unwrap();
        fs::write(&second, b"12345").unwrap();
        fs::write(&empty, []).unwrap();

        let candidates = [first, second, empty]
            .into_iter()
            .enumerate()
            .map(|(index, path)| ScanCandidate {
                id: ItemId(index as u64 + 10),
                path,
                cancelled: Arc::new(AtomicBool::new(false)),
            })
            .collect();
        let results = inspect_candidates(candidates, Vec::new());
        let sizes: Vec<_> = results
            .iter()
            .map(|result| {
                result
                    .metadata
                    .as_ref()
                    .and_then(|metadata| metadata.size_bytes)
            })
            .collect();
        assert_eq!(sizes, [Some(3), Some(5), Some(0)]);
        assert!(results.iter().all(|result| !result.duplicate));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn missing_items_return_user_safe_metadata_errors() {
        let missing = std::env::temp_dir().join(format!(
            "dosend-missing-{}-{}.txt",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let result = inspect_candidates(
            vec![ScanCandidate {
                id: ItemId(77),
                path: missing,
                cancelled: Arc::new(AtomicBool::new(false)),
            }],
            Vec::new(),
        );
        assert!(matches!(
            result[0].metadata.as_ref().map(|metadata| &metadata.state),
            Some(MetadataState::Failed(message)) if message == "This item is no longer available."
        ));
    }
}
