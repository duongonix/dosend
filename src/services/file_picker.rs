#[cfg(target_os = "android")]
mod android;
#[cfg(not(target_os = "android"))]
mod folders;
#[cfg(any(target_os = "android", test))]
mod tree;

use crate::domain::send::ContentType;

pub enum Selection {
    Paths(Vec<std::path::PathBuf>),
    Documents(Vec<crate::domain::send::SelectedItem>),
}

#[derive(Debug)]
pub struct PickerError;

pub async fn pick(content_type: ContentType) -> Result<Option<Selection>, PickerError> {
    #[cfg(target_os = "android")]
    {
        android::pick(content_type, false)
            .await
            .map(|items| items.map(Selection::Documents))
            .map_err(|_| PickerError)
    }
    #[cfg(not(target_os = "android"))]
    {
        let paths = nsh_core::element::pick_paths(request_for(content_type))
            .await
            .map_err(|_| PickerError)?;
        if content_type != ContentType::Folders {
            return Ok(paths.map(Selection::Paths));
        }
        let Some(paths) = paths else {
            return Ok(None);
        };
        let items = nsh_core::element::blocking(move || folders::expand_paths(paths))
            .await
            .map_err(|_| PickerError)??;
        Ok(Some(Selection::Documents(items)))
    }
}

pub async fn pick_qr_image() -> Result<Option<Selection>, PickerError> {
    #[cfg(target_os = "android")]
    {
        android::pick(ContentType::Media, true)
            .await
            .map(|items| items.map(Selection::Documents))
            .map_err(|_| PickerError)
    }
    #[cfg(not(target_os = "android"))]
    {
        nsh_core::element::pick_paths(
            OpenDialog::files()
                .multiple(false)
                .filter(FileFilter::new(
                    "Images",
                    ["png", "jpg", "jpeg", "webp", "bmp"],
                ))
                .title(t!("dialogs.qr_scan_image")),
        )
        .await
        .map(|paths| paths.map(Selection::Paths))
        .map_err(|_| PickerError)
    }
}

#[cfg(target_os = "android")]
pub async fn pick_receive_tree() -> Result<Option<String>, PickerError> {
    android::pick_receive_tree().await.map_err(|_| PickerError)
}
use nsh_core::file_dialog::{FileFilter, OpenDialog};

pub fn request_for(content_type: ContentType) -> OpenDialog {
    match content_type {
        ContentType::Folders => OpenDialog::folders()
            .multiple(true)
            .title(t!("picker.select_folders"))
            .button_label(t!("picker.add_folders")),
        ContentType::Media => OpenDialog::files()
            .multiple(true)
            .filter(FileFilter::new(
                "Photos and videos",
                [
                    "png", "jpg", "jpeg", "webp", "gif", "heic", "bmp", "mp4", "mkv", "mov",
                    "webm", "avi", "m4v",
                ],
            ))
            .title(t!("picker.select_media"))
            .button_label(t!("picker.add_media")),
        ContentType::Files | ContentType::Text => OpenDialog::files()
            .multiple(true)
            .title(t!("picker.select_files"))
            .button_label(t!("picker.add_files")),
    }
}
