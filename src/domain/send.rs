use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use uuid::Uuid;

static NEXT_ITEM_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentType {
    Files,
    Folders,
    Media,
    Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendFlowStep {
    ContentSelection,
    TextComposition,
    RecipientSelection,
    Transferring,
    Completed,
    IncomingTransfer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ItemId(pub u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PayloadSource {
    LocalPath(PathBuf),
    AndroidContentUri { uri: String, persisted_read: bool },
    Text(String),
}

impl PayloadSource {
    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::LocalPath(path) => Some(path),
            Self::Text(_) | Self::AndroidContentUri { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PayloadKind {
    File,
    Directory,
    Image,
    Video,
    Audio,
    Document,
    Archive,
    Text,
    Unknown,
}

impl PayloadKind {
    pub fn from_extension(extension: Option<&str>, directory: bool) -> Self {
        if directory {
            return Self::Directory;
        }
        match extension.unwrap_or_default().to_ascii_lowercase().as_str() {
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "heic" | "bmp" => Self::Image,
            "mp4" | "mkv" | "mov" | "webm" | "avi" | "m4v" => Self::Video,
            "mp3" | "wav" | "flac" | "m4a" | "ogg" | "aac" => Self::Audio,
            "zip" | "rar" | "7z" | "tar" | "gz" | "xz" => Self::Archive,
            "pdf" | "doc" | "docx" | "txt" | "rtf" | "odt" => Self::Document,
            "" => Self::Unknown,
            _ => Self::File,
        }
    }

    pub fn mime_type(self, extension: Option<&str>) -> Option<String> {
        let ext = extension.unwrap_or_default().to_ascii_lowercase();
        let mime = match self {
            Self::Image => match ext.as_str() {
                "jpg" | "jpeg" => "image/jpeg",
                "svg" => "image/svg+xml",
                _ => "image/*",
            },
            Self::Video => "video/*",
            Self::Audio => "audio/*",
            Self::Archive => "application/zip",
            Self::Document => match ext.as_str() {
                "pdf" => "application/pdf",
                "txt" => "text/plain",
                _ => "application/octet-stream",
            },
            Self::Text => "text/plain",
            Self::Directory | Self::Unknown => return None,
            Self::File => "application/octet-stream",
        };
        Some(mime.to_owned())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MetadataState {
    Pending,
    Ready,
    Partial,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectedItem {
    pub id: ItemId,
    pub source: PayloadSource,
    pub display_name: String,
    pub kind: PayloadKind,
    pub extension: Option<String>,
    pub size_bytes: Option<u64>,
    pub mime_type: Option<String>,
    pub metadata_state: MetadataState,
}

impl SelectedItem {
    pub fn pending_path(path: PathBuf, directory: bool) -> Self {
        let display_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        let extension = path
            .extension()
            .map(|extension| extension.to_string_lossy().into_owned());
        let kind = PayloadKind::from_extension(extension.as_deref(), directory);
        Self {
            id: ItemId(NEXT_ITEM_ID.fetch_add(1, Ordering::Relaxed)),
            source: PayloadSource::LocalPath(path),
            display_name,
            kind,
            extension,
            size_bytes: None,
            mime_type: kind.mime_type(None),
            metadata_state: MetadataState::Pending,
        }
    }

    pub fn android_document(
        uri: String,
        persisted_read: bool,
        name: String,
        size: Option<u64>,
        mime: Option<String>,
        directory: bool,
    ) -> Self {
        let extension = name
            .rsplit_once('.')
            .map(|(_, extension)| extension.to_owned());
        let kind = PayloadKind::from_extension(extension.as_deref(), directory);
        Self {
            id: ItemId(NEXT_ITEM_ID.fetch_add(1, Ordering::Relaxed)),
            source: PayloadSource::AndroidContentUri {
                uri,
                persisted_read,
            },
            display_name: name,
            kind,
            extension,
            size_bytes: size,
            mime_type: mime,
            metadata_state: if directory {
                MetadataState::Partial
            } else {
                MetadataState::Ready
            },
        }
    }

    pub fn text(text: String) -> Self {
        Self {
            id: ItemId(NEXT_ITEM_ID.fetch_add(1, Ordering::Relaxed)),
            display_name: "Text message".to_owned(),
            size_bytes: Some(text.len() as u64),
            source: PayloadSource::Text(text),
            kind: PayloadKind::Text,
            extension: None,
            mime_type: Some("text/plain".to_owned()),
            metadata_state: MetadataState::Ready,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SendDraft {
    pub content_type: ContentType,
    pub selected_device: Option<Uuid>,
    pub items: Vec<SelectedItem>,
}

impl Default for SendDraft {
    fn default() -> Self {
        Self {
            content_type: ContentType::Files,
            selected_device: None,
            items: Vec::new(),
        }
    }
}

impl SendDraft {
    pub fn append_documents(&mut self, items: Vec<SelectedItem>) {
        for item in items {
            let duplicate =
                self.items
                    .iter()
                    .any(|previous| match (&previous.source, &item.source) {
                        (
                            PayloadSource::AndroidContentUri { uri: a, .. },
                            PayloadSource::AndroidContentUri { uri: b, .. },
                        ) => a == b,
                        _ => previous.source == item.source,
                    });
            if !duplicate {
                self.items.push(item);
            }
        }
    }

    pub fn add_pending_paths(
        &mut self,
        paths: impl IntoIterator<Item = PathBuf>,
        folders: bool,
    ) -> Vec<ItemId> {
        let mut ids = Vec::new();
        for path in paths {
            let item = SelectedItem::pending_path(path, folders);
            ids.push(item.id);
            self.items.push(item);
        }
        ids
    }

    pub fn add_text(&mut self, text: String) {
        self.items
            .retain(|item| !matches!(item.source, PayloadSource::Text(_)));
        self.items.push(SelectedItem::text(text));
        self.content_type = ContentType::Text;
    }

    pub fn remove_item(&mut self, id: ItemId) -> bool {
        let before = self.items.len();
        self.items.retain(|item| item.id != id);
        self.items.len() != before
    }

    pub fn clear_items(&mut self) {
        self.items.clear();
    }

    pub fn total_size(&self) -> DraftSize {
        self.items
            .iter()
            .fold(DraftSize::default(), |mut total, item| {
                match item.size_bytes {
                    Some(size) => total.known_bytes = total.known_bytes.saturating_add(size),
                    None => total.unknown_count += 1,
                }
                total
            })
    }

    pub fn has_pending_metadata(&self) -> bool {
        self.items
            .iter()
            .any(|item| item.metadata_state == MetadataState::Pending)
    }

    pub fn has_metadata_errors(&self) -> bool {
        self.items
            .iter()
            .any(|item| matches!(item.metadata_state, MetadataState::Failed(_)))
    }

    pub fn is_sendable(&self, recipient_available: bool) -> bool {
        !self.items.is_empty()
            && self.selected_device.is_some()
            && recipient_available
            && !self.has_pending_metadata()
            && !self.has_metadata_errors()
    }

    pub fn path_sources(&self) -> Vec<PathBuf> {
        self.items
            .iter()
            .filter_map(|item| match &item.source {
                PayloadSource::LocalPath(path) => Some(path.clone()),
                PayloadSource::Text(_) | PayloadSource::AndroidContentUri { .. } => None,
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DraftSize {
    pub known_bytes: u64,
    pub unknown_count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferStatus {
    Transferring,
    Paused,
    Completed,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferSession {
    pub id: u64,
    pub draft: SendDraft,
    pub status: TransferStatus,
    pub current_index: usize,
    pub progress_percent: u8,
}

impl TransferSession {
    pub fn new(id: u64, draft: SendDraft) -> Self {
        Self {
            id,
            draft,
            status: TransferStatus::Transferring,
            current_index: 0,
            progress_percent: 0,
        }
    }
}

pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn adds_and_removes_selected_items_without_touching_sources() {
        let root = std::env::temp_dir().join(format!(
            "dosend-draft-{}-{}",
            std::process::id(),
            NEXT_ITEM_ID.load(Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("ảnh mùa hè.png");
        fs::write(&path, b"source bytes").unwrap();
        let mut draft = SendDraft::default();
        let ids = draft.add_pending_paths([path.clone()], false);
        assert_eq!(draft.items[0].display_name, "ảnh mùa hè.png");
        assert_eq!(draft.items[0].kind, PayloadKind::Image);
        assert!(draft.remove_item(ids[0]));
        assert_eq!(fs::read(&path).unwrap(), b"source bytes");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn total_size_tracks_unknown_and_large_files_without_overflow() {
        let mut draft = SendDraft::default();
        let first = SelectedItem::text("abc".to_owned());
        let mut second = SelectedItem::text(String::new());
        second.size_bytes = Some(u64::MAX);
        let mut third = SelectedItem::text(String::new());
        third.size_bytes = None;
        draft.items.extend([first, second, third]);
        assert_eq!(draft.total_size().known_bytes, u64::MAX);
        assert_eq!(draft.total_size().unknown_count, 1);
    }

    #[test]
    fn formats_sizes_and_categorizes_extensions() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(1024), "1.00 KB");
        assert_eq!(
            PayloadKind::from_extension(Some("ZIP"), false),
            PayloadKind::Archive
        );
        assert_eq!(
            PayloadKind::from_extension(None, true),
            PayloadKind::Directory
        );
    }

    #[test]
    fn requires_readable_items_and_an_available_selected_recipient() {
        let mut draft = SendDraft::default();
        draft.items.push(SelectedItem::text("hello".to_owned()));
        assert!(!draft.is_sendable(true));
        draft.selected_device = Some(Uuid::from_u128(7));
        assert!(!draft.is_sendable(false));
        assert!(draft.is_sendable(true));
        draft.items[0].metadata_state = MetadataState::Failed("unavailable".to_owned());
        assert!(!draft.is_sendable(true));
    }
}
