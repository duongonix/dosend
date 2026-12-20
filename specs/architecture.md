# Architecture

Dosend is a Native Shell 0.7.2 application with a shared Rust application core. Desktop composition is used on Windows, macOS and Linux; mobile composition is used on Android and iOS. Platform-specific picker, storage and lifecycle code stays behind adapters.

## Modules

- `src/app.rs`, `src/app/` — navigation, reactive state, persisted setting updates, receiver decisions and transfer-session UI state.
- `src/domain/` — device/request/transfer/history models and validation independent of UI rendering.
- `src/services/settings.rs` — versioned settings model, defaults, migration and platform-aware receive destinations. `network_enabled` is runtime-only and skipped during serialization.
- `src/services/security.rs` — salted PBKDF2-HMAC-SHA256 PIN verifier, challenge proofs, expiry, replay binding and rate limits. It stores a verifier, never a plaintext PIN.
- `src/services/discovery/` — persistent device and TLS identities, mDNS, bounded peer probes, reciprocal introductions, route registry and the serialized network controller.
- `src/services/requests/` — bounded metadata-only request validation, inbox, receiver decisions, request token checks and pinned TLS client operations.
- `src/services/transfer/` — accepted-session binary sender/receiver, 256 KiB streaming buffers, four file workers, BLAKE3 verification, progress events and collision-safe finalization.
- `src/services/transfer/storage.rs` and `storage_android.rs` — filesystem destination validation and Android SAF document-tree staging/publishing.
- `src/services/history.rs` — bounded local transfer history read/write and per-file terminal records.
- `src/services/file_picker/` and `file_metadata.rs` — native selection, opaque Android content URIs, metadata and cancellable folder scans.
- `src/ui/` — existing Colorful Bento desktop/mobile compositions, settings groups, dialogs, settings controls and transfer views.
- `locales/en.yml`, `locales/vi.yml` — English and Vietnamese strings.

## Settings and transfer flow

Settings schema v2 is stored through Native Shell `Storage`; the storage API updates its in-memory view synchronously and dispatches platform backend writes on its own thread. Failed `set_item` calls do not commit the new settings to application state. Legacy visibility data is migrated and missing fields use safe defaults. The PIN verifier has a separate key. A stale `require_pin=true` setting without a valid verifier is repaired to disabled when persistence succeeds; if repair fails, PIN-required acceptance stays fail-closed and Settings reports the storage problem.

An incoming request is validated and stored in a bounded inbox. Quick Save uses the same accept/authorization/data path as a user decision, requires a valid nonzero sender certificate fingerprint, and cannot bypass a configured PIN. Favorites bind a stable UUID to an exact certificate fingerprint; a changed fingerprint blocks automatic acceptance. The receive destination is revalidated and snapshotted when the request is accepted, so subsequent setting changes do not redirect that session. Send/receive history and Auto Finish policy are also snapshotted for each accepted session.

The sender expands a selected folder into bounded file entries with validated slash-separated relative names and reads each source through the platform storage adapter. Symlinks and special files are rejected; empty directories are omitted. Files stream as raw bytes over TLS. The receiver streams into a private temporary file, verifies the appended BLAKE3 digest, then safely recreates each validated parent segment and publishes without overwriting existing files. Desktop publication rejects symlinked path segments; Android document-tree publication uses a staging file and SAF document operations to create nested directories instead of treating a content URI as a filesystem path.

The single discovery controller serializes Start, Stop and Restart. Stopping withdraws mDNS, closes the listener, cancels pending/active request sessions and disables new network-dependent sends. The runtime-only state is not retained as a preference; a new launch returns to the current default startup behavior.

## Platform boundaries and verification

NSH provides native window composition, pickers, notifications and shared storage. Android SAF is accessed through the Android JNI adapter with persisted tree permission. iOS and desktop pickers continue through their platform-specific NSH/file-dialog paths.

`nsh.json` grants the NSH capabilities used by the app: one normal app window, application controls, file picking, clipboard access, notifications and sharing. Window grants stay limited to one normal window because the desktop root declares only its main window.

Dosend is shipped as a native application for Windows, macOS, Linux, Android and iOS. The NSH WebAssembly app target and its web-only service/UI adapters have been removed. `dosend-web/` is a separate static product website and does not implement file transfer. Native pickers, storage, discovery and lifecycle integrations remain behind their existing platform adapters.

Windows source checks and automated tests are the agent verification target. Android SAF source exists, but this task's Android build and runtime have not been verified under the project `AGENTS.md`; the owner verifies Android, macOS, Linux and iOS. See [protocol](protocol.md), [send flow](architecture/send-flow.md), [transfer engine](networking/file-transfer-engine.md) and [progress](progress.md).
