# Send Files — Android and iOS

## Selection and shared state

The mobile flow uses the existing safe-area shell, localized category selection, text composer and Selected Files/Recipients page. Files, Folders, Photos & Videos launch their native picker directly; there is no category Continue button. Add more appends real items and preserves previous IDs. Canceling the picker preserves the draft.

The prior Android list put an unconstrained VirtualList inside a fixed-height Scroll. The summary/count read SendDraft correctly, but the virtual viewport itself had no concrete height. The list now owns its viewport: a normal column for 1–5 items, a VirtualList with explicit 240 px height above five items, no wrapping list Scroll. The current API 37 x86_64 emulator run verified actual names, sizes, thirteen-item scrolling and fixed controls. A second runtime issue was found after scrolling/removal: NSH recycles cell content, so both Position.index() and the current draft must be read inside a dynamic binding. This was fixed in mobile and desktop virtual rows, with a failing-then-passing regression and a final native removal check.

Rows are 48 dp: fixed 32 dp type icon, flexible single-line ellipsized filename, right-aligned 74 dp size, and 44 dp remove target. The group grows by 48 dp per item up to 240 dp (empty height 64 dp). Add more is a separate full-width 48 dp button below the group. Summary and rows use the same logical items.

## Android storage adapter

Installed NSH 0.7.2 pick_paths uses ContentResolver to stream copies into cache before returning local paths. The app now uses the supported `nsh::activity::start_for_result` bridge instead, retaining its activity/configuration lifecycle handling without patching NSH or generated Java.

The Rust-only adapter issues SAF OPEN_DOCUMENT (multiple files; MIME filters for images/video) or OPEN_DOCUMENT_TREE. After the result it queries `_display_name`, `_size` and MIME through ContentResolver on a blocking worker. It keeps opaque content URIs and read-access state in SelectedItem; it attempts persisted READ only when the returned flags allow it. No broad storage/media permission, whole-file read, pre-transfer cache copy or PathBuf(content://) is used.

Metadata becomes visible with the provider's real display name and available size when the background query returns. Unknown sizes display the localized unavailable-size label, never 0 B; folder size remains unknown instead of recursively copying the tree. A failed/revoked provider query reports a picker error and preserves the previous draft. Cursors are closed, JNI local frames bound references, and results are bounded to 256 documents per picker answer. URI duplicates ignore differences in permission flags.

iOS retains its existing NSH picker adapter. macOS/Linux/iOS runtime behavior has not been verified in this task.

## Incoming and outgoing requests

Explicitly pressing a recipient sends metadata through the existing pinned HTTPS endpoint. Send is the same guarded command. No simulated progress or completion follows it. A waiting notice describes what the ACK means and expires after 60 seconds.

Incoming metadata appears in a global safe-area dialog on any page, with real sender/item metadata and Dismiss. The old manual Receive mock has been replaced by a readiness explanation. Native notifications are optional through NSH; denying permission leaves the in-app dialog working. Reception is limited to a running app.

See [protocol](../protocol.md) and [current verification](../testing/transfer-requests.md). The owner explicitly authorized Android emulator verification for this task, overriding the usual Windows-only testing rule for this run. The current APK was packaged, installed and exercised on the emulator. Actual captures and routing/physical-device limitations are recorded in the verification document.
