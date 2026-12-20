use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[cfg(target_os = "android")]
use std::fs::OpenOptions;

use crate::domain::request::{RequestItem, safe_relative_path};

pub fn final_name(item: &RequestItem) -> String {
    if item.kind != "text" || Path::new(&item.name).extension().is_some() {
        return item.name.clone();
    }
    match item.name.rsplit_once('/') {
        Some((parent, leaf)) => format!("{parent}/{leaf}.txt"),
        None => format!("{}.txt", item.name),
    }
}

pub fn publish_no_overwrite(temp: &Path, root: &Path, name: &str) -> io::Result<PathBuf> {
    if !safe_relative_path(name) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "unsafe relative receive name",
        ));
    }
    let parent = ensure_relative_directories(root, name)?;
    let leaf = name
        .rsplit('/')
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "receive name is empty"))?;
    #[cfg(target_os = "android")]
    {
        return publish_by_reserved_rename(temp, &parent, leaf);
    }
    #[cfg(not(target_os = "android"))]
    {
        for index in 1..=10_000_u32 {
            let candidate = candidate_path(&parent, leaf, index);
            match fs::hard_link(temp, &candidate) {
                Ok(()) => {
                    fs::remove_file(temp)?;
                    return Ok(candidate);
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "too many files with the same name",
        ))
    }
}

fn ensure_relative_directories(root: &Path, name: &str) -> io::Result<PathBuf> {
    let mut current = root.to_path_buf();
    let mut components = name.split('/').peekable();
    while let Some(component) = components.next() {
        if components.peek().is_none() {
            break;
        }
        current.push(component);
        match fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
            Ok(_) => return Err(unsafe_directory()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                match fs::create_dir(&current) {
                    Ok(()) => {}
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(error),
                }
                let metadata = fs::symlink_metadata(&current)?;
                if !metadata.is_dir() || metadata.file_type().is_symlink() {
                    return Err(unsafe_directory());
                }
            }
            Err(error) => return Err(error),
        }
    }
    Ok(current)
}

fn unsafe_directory() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "receive path contains an unsafe directory",
    )
}

#[cfg(target_os = "android")]
fn publish_by_reserved_rename(temp: &Path, parent: &Path, name: &str) -> io::Result<PathBuf> {
    for index in 1..=10_000_u32 {
        let candidate = candidate_path(parent, name, index);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(reservation) => {
                drop(reservation);
                match fs::rename(temp, &candidate) {
                    Ok(()) => return Ok(candidate),
                    Err(error) => {
                        let _ = fs::remove_file(&candidate);
                        return Err(error);
                    }
                }
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "too many files with the same name",
    ))
}

fn candidate_path(parent: &Path, name: &str, index: u32) -> PathBuf {
    if index == 1 {
        return parent.join(name);
    }
    let path = Path::new(name);
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    match path.extension() {
        Some(extension) => parent.join(format!("{stem} ({index}).{}", extension.to_string_lossy())),
        None => parent.join(format!("{name} ({index})")),
    }
}
