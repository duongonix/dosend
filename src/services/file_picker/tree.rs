//! Bounded traversal of document-provider trees. Document IDs remain opaque.
use std::collections::HashSet;

use crate::domain::request::{MAX_ITEMS, safe_name, safe_relative_path};

const MAX_DIRECTORIES: usize = 1024;

pub(super) struct Child {
    pub id: String,
    pub name: String,
    pub mime: Option<String>,
    pub size: Option<u64>,
    pub directory: bool,
}

pub(super) struct File {
    pub child: Child,
    pub relative: String,
}

#[derive(Debug)]
pub(super) enum TreeError<E> {
    Provider(E),
    Invalid,
}

pub(super) fn expand<E>(
    root_id: String,
    root_name: String,
    mut children: impl FnMut(&str) -> Result<Vec<Child>, E>,
) -> Result<Vec<File>, TreeError<E>> {
    if root_id.is_empty() || !safe_name(&root_name) {
        return Err(TreeError::Invalid);
    }
    let mut pending = vec![(root_id, root_name)];
    let mut seen = HashSet::new();
    let mut directories = 1usize;
    let mut files = Vec::new();
    while let Some((id, parent)) = pending.pop() {
        if !seen.insert(id.clone()) {
            return Err(TreeError::Invalid);
        }
        for child in children(&id).map_err(TreeError::Provider)? {
            if child.id.is_empty() || !safe_name(&child.name) {
                return Err(TreeError::Invalid);
            }
            let relative = format!("{parent}/{}", child.name);
            if !safe_relative_path(&relative) {
                return Err(TreeError::Invalid);
            }
            if child.directory {
                directories += 1;
                if directories > MAX_DIRECTORIES {
                    return Err(TreeError::Invalid);
                }
                pending.push((child.id, relative));
            } else {
                if files.len() >= MAX_ITEMS {
                    return Err(TreeError::Invalid);
                }
                files.push(File { child, relative });
            }
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn child(id: &str, name: &str, directory: bool) -> Child {
        Child {
            id: id.into(),
            name: name.into(),
            mime: None,
            size: Some(3),
            directory,
        }
    }

    #[test]
    fn expands_nested_files_with_relative_names() {
        let files = expand("root".into(), "Ảnh".into(), |id| {
            Ok::<_, ()>(match id {
                "root" => vec![child("a", "one.txt", false), child("dir", "sub", true)],
                "dir" => vec![child("b", "two.txt", false)],
                _ => vec![],
            })
        })
        .unwrap();
        assert_eq!(files[0].relative, "Ảnh/one.txt");
        assert_eq!(files[1].relative, "Ảnh/sub/two.txt");
        assert_eq!(files[0].child.id, "a");
        assert_eq!(files[0].child.size, Some(3));
        assert_eq!(files[0].child.mime, None);
    }

    #[test]
    fn propagates_provider_errors() {
        assert!(matches!(
            expand("root".into(), "root".into(), |_| Err("unavailable")),
            Err(TreeError::Provider("unavailable"))
        ));
    }

    #[test]
    fn rejects_cycles_unsafe_names_and_excess_files() {
        assert!(
            expand("root".into(), "root".into(), |_| {
                Ok::<_, ()>(vec![child("root", "again", true)])
            })
            .is_err()
        );
        assert!(
            expand("root".into(), "root".into(), |_| {
                Ok::<_, ()>(vec![child("x", "../escape", false)])
            })
            .is_err()
        );
        assert!(
            expand("root".into(), "root".into(), |_| {
                Ok::<_, ()>(
                    (0..=MAX_ITEMS)
                        .map(|i| child(&i.to_string(), "file", false))
                        .collect(),
                )
            })
            .is_err()
        );
    }
}
