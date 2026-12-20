use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::{
    domain::{
        request::{MAX_ITEMS, safe_relative_path},
        send::{MetadataState, SelectedItem},
    },
    services::file_picker::PickerError,
};

const MAX_DIRECTORY_NODES: usize = 1024;

pub(super) fn expand_paths(paths: Vec<PathBuf>) -> Result<Vec<SelectedItem>, PickerError> {
    let mut files = Vec::new();
    for path in paths {
        let metadata = fs::symlink_metadata(&path).map_err(|_| PickerError)?;
        if metadata.file_type().is_symlink() {
            return Err(PickerError);
        }
        if metadata.is_file() {
            push_file(path.clone(), file_label(&path)?, &mut files)?;
        } else if metadata.is_dir() {
            expand_directory(&path, &mut files)?;
        } else {
            return Err(PickerError);
        }
    }
    Ok(files)
}

fn expand_directory(root: &Path, files: &mut Vec<SelectedItem>) -> Result<(), PickerError> {
    let root_name = file_label(root)?;
    let mut pending = vec![(root.to_path_buf(), root_name)];
    let mut visited = 0usize;
    while let Some((directory, relative)) = pending.pop() {
        visited += 1;
        if visited > MAX_DIRECTORY_NODES {
            return Err(PickerError);
        }
        let mut entries = Vec::new();
        for entry in fs::read_dir(&directory).map_err(|_| PickerError)? {
            if entries.len() >= MAX_ITEMS {
                return Err(PickerError);
            }
            entries.push(entry.map_err(|_| PickerError)?);
        }
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let name = entry.file_name().into_string().map_err(|_| PickerError)?;
            let child_relative = format!("{relative}/{name}");
            if !safe_relative_path(&child_relative) {
                return Err(PickerError);
            }
            let kind = entry.file_type().map_err(|_| PickerError)?;
            if kind.is_symlink() {
                return Err(PickerError);
            }
            if kind.is_dir() {
                pending.push((path, child_relative));
            } else if kind.is_file() {
                push_file(path, child_relative, files)?;
            } else {
                return Err(PickerError);
            }
        }
    }
    Ok(())
}

fn push_file(
    path: PathBuf,
    relative: String,
    files: &mut Vec<SelectedItem>,
) -> Result<(), PickerError> {
    if files.len() >= MAX_ITEMS || !safe_relative_path(&relative) {
        return Err(PickerError);
    }
    let metadata = fs::symlink_metadata(&path).map_err(|_| PickerError)?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(PickerError);
    }
    let mut item = SelectedItem::pending_path(path, false);
    item.display_name = relative;
    item.size_bytes = Some(metadata.len());
    item.mime_type = item
        .kind
        .mime_type(item.extension.as_deref())
        .or_else(|| Some("application/octet-stream".to_owned()));
    item.metadata_state = MetadataState::Ready;
    files.push(item);
    Ok(())
}

fn file_label(path: &Path) -> Result<String, PickerError> {
    path.file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .ok_or(PickerError)
}
