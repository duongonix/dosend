# Native File Picker

## Shared implementation

`src/services/file_picker.rs` maps the Send Files content type to a Native Shell 0.7.2 `OpenDialog`. File and media selection allow multiple choices; media filters cover common image/video extensions. Folder selection requests multiple folders where the platform supports it. `src/ui/send/mod.rs` invokes the verified `nsh_core::prelude::pick_paths` API from an NSH task.

Picker cancellation leaves the current screen and draft intact. An open failure produces inline feedback. Selected paths are passed to a background metadata scan; files are not opened or copied for display on Windows.

## Windows

NSH provides the native desktop dialog. The result is held as `PathBuf`, preserving platform path semantics for metadata operations. Files, multiple files, folders, and mixed dropped items are supported by the SendDraft scanner.

## Android

The same NSH picker API routes to Android document/media selection. In NSH 0.7.2 the picker returns app-owned cache paths for selected documents to Rust; this implementation scans those paths instead of treating a `content://` URI as a normal filesystem path. Folder picking is constrained by the Android provider and NSH backend; multi-folder behavior must be confirmed by the user on-device.

The Android package/runtime has not been checked in this task. No Android runtime verification is claimed.
