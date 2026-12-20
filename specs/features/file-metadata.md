# File Metadata

## Model and lifecycle

`domain::send::SelectedItem` stores an `ItemId`, `PayloadSource`, display name, `PayloadKind`, extension, optional `u64` byte size, optional MIME type and `MetadataState`. `PayloadSource` distinguishes `LocalPath(PathBuf)` from UTF-8 text.

`queue_paths` creates pending items from the returned paths, appends them to `SendDraft`, and enqueues the metadata batch before switching to Selected Files. The picker task belongs to the content-selection screen, which NSH disposes during navigation; enqueueing first preserves the work. `install_metadata_dispatcher` captures the App owner before creating its effect, then starts each worker and watchdog inside `app_owner.run`. An effect has its own owner: draining its command signal reruns the effect and cancels any tasks created directly inside it. Explicitly using App's owner lets the tasks survive both queue draining and screen disposal. A vector queue preserves independent overlapping batches instead of letting a single replaceable command signal overwrite earlier work. The display name and extension come from the path, so rows render before size/type inspection finishes. Results update those same rows by stable item ID. The row size label reads the latest draft state through its own reactive child, so virtual-list cell reuse cannot keep displaying a stale Pending label after metadata changes.

## Extraction and failure handling

`services::file_metadata` uses filesystem metadata only; it does not read file contents, allocate by file size, hash files or create thumbnails. NSH `blocking` runs metadata and recursive folder scans away from the UI thread. UI state is updated after the batch returns. Removing an item or closing the flow signals its cancellation token; generation IDs prevent stale results from replacing newer draft state. A 30-second watchdog marks a stalled metadata batch unavailable so rows cannot remain in Pending forever; a late result is ignored.

Regular-file size uses native metadata length. Folder size uses iterative traversal and saturating addition. Unreadable entries make a folder result Partial; symlinks are skipped and never followed. An unavailable size becomes an explicit terminal status rather than a permanent loading state. A failed path gets a translated error and can be removed or selected again.

Common image, video, audio, archive and document extensions map to `PayloadKind`; unknown extensions remain a general file. Duplicate detection uses `same-file` handles when both paths resolve, then canonical/original `PathBuf` fallback.

## Platform behavior and pending-state fix

The shared scanner accepts local `PathBuf` sources. The NSH 0.7.2 Android picker returns app-owned cache paths for selected document streams; the Rust flow scans those paths rather than treating a raw `content://` URI as a filesystem path. Provider behavior and permission recovery still require Android verification.

The selected rows appear immediately and metadata runs off the UI thread. Selection enqueues each batch; the dispatcher starts it under the captured App owner, supports independent overlapping batches, and has a 30-second failure fallback for stalled workers. Successful scans update the row; unreadable or timed-out items become Unavailable and can be removed or selected again. The draft summary shows “Size unavailable” after terminal failures instead of continuing to say “Calculating size…”. NSH Core regression tests verify the production dispatcher and real blocking scanner for a file, nested folder, and missing path. All three reproduce persistent Pending with effect-owned tasks and pass with App-owned tasks. The Windows executable builds, but native picker completion remains manually unverified because foreground input switched to another app during the UI check. Android and other non-Windows provider behavior remains for user verification.
