use std::{
    fs::{self, File, OpenOptions},
    io::{self, Cursor, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use uuid::Uuid;

use crate::domain::send::{PayloadSource, SelectedItem};
use crate::services::settings::ReceiveDestination;

mod paths;
pub use paths::{final_name, publish_no_overwrite};

type SegmentHashes = Vec<Option<[u8; 32]>>;

#[derive(Debug)]
pub enum PublishedFile {
    Filesystem(PathBuf),
    AndroidDocument(String),
}

pub fn open_source(item: &SelectedItem) -> io::Result<(Box<dyn Read + Send>, Option<u64>)> {
    match &item.source {
        PayloadSource::LocalPath(path) => {
            let metadata = fs::symlink_metadata(path)?;
            if !metadata.file_type().is_file() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "selected source is not a regular file",
                ));
            }
            Ok((Box::new(File::open(path)?), Some(metadata.len())))
        }
        PayloadSource::Text(value) => Ok((
            Box::new(Cursor::new(value.as_bytes().to_vec())),
            Some(value.len() as u64),
        )),
        PayloadSource::AndroidContentUri { uri, .. } => {
            #[cfg(target_os = "android")]
            {
                let file = storage_android::open_content_uri(uri)?;
                let metadata = file.metadata().ok().filter(|metadata| metadata.is_file());
                Ok((Box::new(file), metadata.map(|metadata| metadata.len())))
            }
            #[cfg(not(target_os = "android"))]
            {
                let _ = uri;
                Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "Android document sources are only readable on Android",
                ))
            }
        }
    }
}

pub fn receive_root(override_root: Option<&Path>) -> io::Result<PathBuf> {
    let root = match override_root {
        Some(path) => path.to_path_buf(),
        None => default_receive_root()?,
    };
    fs::create_dir_all(&root)?;
    let metadata = fs::symlink_metadata(&root)?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "receive folder is not a normal directory",
        ));
    }
    fs::canonicalize(root)
}

pub fn validate_receive_destination(override_root: Option<&Path>) -> io::Result<PathBuf> {
    let root = receive_root(override_root)?;
    for _ in 0..3 {
        let probe = root.join(format!(".dosend-check-{}", Uuid::new_v4()));
        match OpenOptions::new().write(true).create_new(true).open(&probe) {
            Ok(file) => {
                drop(file);
                fs::remove_file(probe)?;
                return Ok(root);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "unable to reserve receive destination probe",
    ))
}

pub fn validate_destination(destination: &ReceiveDestination) -> io::Result<ReceiveDestination> {
    match destination {
        ReceiveDestination::Default => {
            validate_receive_destination(None)?;
            Ok(ReceiveDestination::Default)
        }
        ReceiveDestination::DesktopDirectory(path) => {
            validate_receive_destination(Some(path)).map(ReceiveDestination::DesktopDirectory)
        }
        ReceiveDestination::AndroidDocumentTree(uri) => {
            #[cfg(target_os = "android")]
            {
                storage_android::validate_document_tree(uri)?;
                Ok(ReceiveDestination::AndroidDocumentTree(uri.clone()))
            }
            #[cfg(not(target_os = "android"))]
            {
                let _ = uri;
                Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "Android document trees are only available on Android",
                ))
            }
        }
    }
}

pub fn receive_root_for_destination(
    destination: &ReceiveDestination,
    override_root: Option<&Path>,
) -> io::Result<PathBuf> {
    if let Some(path) = override_root {
        return receive_root(Some(path));
    }
    match destination {
        ReceiveDestination::Default => receive_root(None),
        ReceiveDestination::DesktopDirectory(path) => receive_root(Some(path)),
        ReceiveDestination::AndroidDocumentTree(_) => {
            #[cfg(target_os = "android")]
            {
                let staging = storage_android::staging_root()?;
                receive_root(Some(&staging))
            }
            #[cfg(not(target_os = "android"))]
            {
                Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "Android document trees are only available on Android",
                ))
            }
        }
    }
}

pub fn publish_received_file(
    destination: &ReceiveDestination,
    temporary: &Path,
    root: &Path,
    name: &str,
    mime_type: Option<&str>,
) -> io::Result<PublishedFile> {
    match destination {
        ReceiveDestination::Default | ReceiveDestination::DesktopDirectory(_) => {
            publish_no_overwrite(temporary, root, name).map(PublishedFile::Filesystem)
        }
        ReceiveDestination::AndroidDocumentTree(uri) => {
            #[cfg(target_os = "android")]
            {
                storage_android::publish_document_tree(uri, temporary, name, mime_type)
                    .map(PublishedFile::AndroidDocument)
            }
            #[cfg(not(target_os = "android"))]
            {
                let _ = (uri, temporary, root, name, mime_type);
                Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "Android document trees are only available on Android",
                ))
            }
        }
    }
}

pub fn remove_published_file(file: &PublishedFile) {
    match file {
        PublishedFile::Filesystem(path) => remove_partial(path),
        PublishedFile::AndroidDocument(uri) => {
            #[cfg(target_os = "android")]
            storage_android::delete_document(uri);
            #[cfg(not(target_os = "android"))]
            let _ = uri;
        }
    }
}

pub fn create_temp(root: &Path, session: Uuid, file_id: u64) -> io::Result<(PathBuf, File)> {
    let path = partial_path(root, session, file_id);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)?;
    Ok((path, file))
}

pub fn open_or_create_temp(
    root: &Path,
    session: Uuid,
    file_id: u64,
    size: u64,
) -> io::Result<(PathBuf, File)> {
    let path = partial_path(root, session, file_id);
    let mut options = OpenOptions::new();
    options.read(true).write(true);
    let file = match options.create_new(true).open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let metadata = fs::symlink_metadata(&path)?;
            if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() > size {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "unsafe or oversized transfer partial",
                ));
            }
            OpenOptions::new().read(true).write(true).open(&path)?
        }
        Err(error) => return Err(error),
    };
    file.set_len(size)?;
    Ok((path, file))
}

const CHECKPOINT_MAGIC: &[u8; 8] = b"DOSSEG01";
const CHECKPOINT_HEADER_BYTES: u64 = 84;

pub fn partial_path(root: &Path, session: Uuid, file_id: u64) -> PathBuf {
    root.join(format!(".dosend-{session}-{file_id}.part"))
}

pub fn checkpoint_path(root: &Path, session: Uuid, file_id: u64) -> PathBuf {
    root.join(format!(".dosend-{session}-{file_id}.meta"))
}

pub fn create_segment_checkpoint(
    root: &Path,
    session: Uuid,
    file_id: u64,
    file_size: u64,
    segment_size: u64,
    file_hash: [u8; 32],
    count: u32,
) -> io::Result<(PathBuf, File)> {
    let path = checkpoint_path(root, session, file_id);
    let bitmap_start = CHECKPOINT_HEADER_BYTES;
    let hashes_start = bitmap_start
        .checked_add(u64::from(count))
        .ok_or_else(|| io::Error::other("checkpoint size overflow"))?;
    let total = hashes_start
        .checked_add(u64::from(count).saturating_mul(32))
        .ok_or_else(|| io::Error::other("checkpoint size overflow"))?;
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)?;
    file.set_len(total)?;
    file.write_all(CHECKPOINT_MAGIC)?;
    file.write_all(session.as_bytes())?;
    file.write_all(&file_id.to_be_bytes())?;
    file.write_all(&file_size.to_be_bytes())?;
    file.write_all(&segment_size.to_be_bytes())?;
    file.write_all(&file_hash)?;
    file.write_all(&count.to_be_bytes())?;
    file.sync_all()?;
    Ok((path, file))
}

pub fn open_segment_checkpoint(
    root: &Path,
    session: Uuid,
    file_id: u64,
    file_size: u64,
    segment_size: u64,
    file_hash: [u8; 32],
    count: u32,
) -> io::Result<(PathBuf, File, SegmentHashes)> {
    let path = checkpoint_path(root, session, file_id);
    let mut file = OpenOptions::new().read(true).write(true).open(&path)?;
    let mut header = [0_u8; CHECKPOINT_HEADER_BYTES as usize];
    file.read_exact(&mut header)?;
    if &header[..8] != CHECKPOINT_MAGIC
        || Uuid::from_slice(&header[8..24]).ok() != Some(session)
        || u64::from_be_bytes(header[24..32].try_into().unwrap_or_default()) != file_id
        || u64::from_be_bytes(header[32..40].try_into().unwrap_or_default()) != file_size
        || u64::from_be_bytes(header[40..48].try_into().unwrap_or_default()) != segment_size
        || header[48..80] != file_hash
        || u32::from_be_bytes(header[80..84].try_into().unwrap_or_default()) != count
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "checkpoint manifest mismatch",
        ));
    }
    let mut completed = Vec::with_capacity(count as usize);
    let mut byte = [0_u8; 1];
    let bitmap_start = CHECKPOINT_HEADER_BYTES;
    let hashes_start = bitmap_start + u64::from(count);
    for index in 0..count {
        file.seek(SeekFrom::Start(bitmap_start + u64::from(index)))?;
        file.read_exact(&mut byte)?;
        match byte[0] {
            0 => completed.push(None),
            1 => {
                let mut hash = [0_u8; 32];
                let offset = hashes_start + u64::from(index) * 32;
                file.seek(SeekFrom::Start(offset))?;
                file.read_exact(&mut hash)?;
                completed.push(Some(hash));
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid checkpoint bit",
                ));
            }
        }
    }
    Ok((path, file, completed))
}

pub fn segment_checkpoint_manifest(
    root: &Path,
    session: Uuid,
    file_id: u64,
    file_size: u64,
) -> io::Result<Option<(u64, [u8; 32])>> {
    let path = checkpoint_path(root, session, file_id);
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsafe transfer checkpoint",
        ));
    }
    let mut file = File::open(path)?;
    let mut header = [0_u8; CHECKPOINT_HEADER_BYTES as usize];
    file.read_exact(&mut header)?;
    let stored_session = Uuid::from_slice(&header[8..24]).ok();
    let stored_file_id = u64::from_be_bytes(header[24..32].try_into().unwrap_or_default());
    let stored_size = u64::from_be_bytes(header[32..40].try_into().unwrap_or_default());
    let segment_size = u64::from_be_bytes(header[40..48].try_into().unwrap_or_default());
    let count = u32::from_be_bytes(header[80..84].try_into().unwrap_or_default());
    let expected_count = file_size
        .checked_add(segment_size.saturating_sub(1))
        .map(|size| size / segment_size.max(1));
    let expected_len = CHECKPOINT_HEADER_BYTES
        .checked_add(u64::from(count).saturating_mul(33))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "checkpoint size overflow"))?;
    if &header[..8] != CHECKPOINT_MAGIC
        || stored_session != Some(session)
        || stored_file_id != file_id
        || stored_size != file_size
        || !(8 * 1024 * 1024..=32 * 1024 * 1024).contains(&segment_size)
        || expected_count != Some(u64::from(count))
        || count == 0
        || count > 131_072
        || metadata.len() != expected_len
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid transfer checkpoint manifest",
        ));
    }
    let mut file_hash = [0_u8; 32];
    file_hash.copy_from_slice(&header[48..80]);
    Ok(Some((segment_size, file_hash)))
}

pub fn checkpoint_segment(
    file: &mut File,
    index: u32,
    count: u32,
    hash: [u8; 32],
) -> io::Result<()> {
    if index >= count {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid segment index",
        ));
    }
    let bitmap = CHECKPOINT_HEADER_BYTES + u64::from(index);
    let hashes = CHECKPOINT_HEADER_BYTES + u64::from(count) + u64::from(index) * 32;
    file.seek(SeekFrom::Start(hashes))?;
    file.write_all(&hash)?;
    file.sync_data()?;
    file.seek(SeekFrom::Start(bitmap))?;
    file.write_all(&[1])?;
    file.sync_data()
}

pub fn clear_checkpoint_segment(file: &mut File, index: u32, count: u32) -> io::Result<()> {
    if index >= count {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid segment index",
        ));
    }
    file.seek(SeekFrom::Start(CHECKPOINT_HEADER_BYTES + u64::from(index)))?;
    file.write_all(&[0])?;
    file.sync_data()
}

pub fn remove_checkpoint(session: Uuid, file_id: u64, root: &Path) {
    let _ = fs::remove_file(checkpoint_path(root, session, file_id));
}

pub fn remove_partial(path: &Path) {
    let _ = fs::remove_file(path);
}

#[cfg(target_os = "android")]
fn default_receive_root() -> io::Result<PathBuf> {
    storage_android::receive_root()
}

#[cfg(target_os = "windows")]
fn default_receive_root() -> io::Result<PathBuf> {
    home_directory("USERPROFILE").map(|home| home.join("Downloads").join("Dosend"))
}

#[cfg(all(not(target_os = "windows"), target_os = "ios"))]
fn default_receive_root() -> io::Result<PathBuf> {
    home_directory("HOME").map(|home| home.join("Documents").join("Dosend"))
}

#[cfg(all(
    not(target_os = "windows"),
    not(target_os = "ios"),
    not(target_os = "android")
))]
fn default_receive_root() -> io::Result<PathBuf> {
    home_directory("HOME").map(|home| home.join("Downloads").join("Dosend"))
}

#[cfg(not(target_os = "android"))]
fn home_directory(variable: &str) -> io::Result<PathBuf> {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "user home folder is unavailable"))
}

#[cfg(target_os = "android")]
#[path = "storage_android.rs"]
mod storage_android;

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use crate::domain::request::RequestItem;

    use super::{create_temp, final_name, publish_no_overwrite, receive_root};

    fn temp_dir() -> PathBuf {
        std::env::temp_dir().join(format!("dosend-storage-{}", uuid::Uuid::new_v4()))
    }

    fn item(name: &str) -> RequestItem {
        RequestItem {
            id: 1,
            name: name.into(),
            kind: "file".into(),
            size_bytes: Some(0),
            mime_type: None,
        }
    }

    #[test]
    fn writes_to_a_normalized_root_and_never_replaces_a_name() {
        let root = temp_dir();
        let canonical = receive_root(Some(&root)).unwrap();
        let (partial, mut file) = create_temp(&canonical, uuid::Uuid::new_v4(), 1).unwrap();
        use std::io::Write;
        file.write_all(b"first").unwrap();
        file.sync_all().unwrap();
        drop(file);
        let first = publish_no_overwrite(&partial, &canonical, "same.txt").unwrap();
        let (partial, mut file) = create_temp(&canonical, uuid::Uuid::new_v4(), 1).unwrap();
        file.write_all(b"second").unwrap();
        file.sync_all().unwrap();
        drop(file);
        let second = publish_no_overwrite(&partial, &canonical, "same.txt").unwrap();
        assert_eq!(fs::read(first).unwrap(), b"first");
        assert_eq!(fs::read(second).unwrap(), b"second");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn text_payloads_get_a_text_extension() {
        let mut text = item("Text message");
        text.kind = "text".into();
        assert_eq!(final_name(&text), "Text message.txt");
        assert_eq!(final_name(&item("photo.png")), "photo.png");
    }
}
