# Send flow architecture

## Shared draft and picker

`domain::send` owns logical SelectedItem values and one SendDraft in AppState. Count, total size and both file-list compositions render that same draft. Stable item IDs survive append/removal and metadata updates.

Sources are LocalPath, AndroidContentUri (opaque URI plus local persisted-read state), or Text. The metadata request DTO is a separate allowlisted type; serializing it cannot expose a source URI/path or text contents.

Desktop/iOS retain NSH pick_paths; desktop filesystem work is dispatched under App's owner before leaving the picker step. Clearing the dispatch effect cannot cancel its worker/watchdog. One desktop dialog host remains mounted across selection/text/confirmation and OS picker returns. Add more appends, cancellation preserves selection, and only the desktop file list scrolls.

Android uses NSH's retained activity-result API with SAF OPEN_DOCUMENT/OPEN_DOCUMENT_TREE. Its adapter queries ContentResolver display name/size/MIME off the engine thread and keeps read grants when supported. It never treats a content URI as a filesystem path or copies a whole file just to display metadata. Unknown provider sizes and folder totals remain unknown. The mobile file viewport uses at most five rows and also shrinks with available window height to reveal the recipient section sooner; overflowing files use a concrete-height VirtualList. Virtual cells on both platforms read Position.index() and the current draft inside dynamic bindings; a captured item snapshot does not follow a recycled cell after scrolling/removal.

## Explicit metadata request command

A confirmation recipient row only selects a UUID. Only the separate Send/Retry button calls `app::requests::submit`. Device-screen row presses open a shared NSH device-info dialog on desktop/mobile. Home no longer contains device rows. Metadata completion, discovery refreshes/reordering, app startup, localization and rendering cannot submit. Rows use native buttons, since an already checked NSH Radio does not emit Change when pressed.

Recipients render as soon as the picker returns, while filesystem metadata is pending. A rescan retains the selectability of already verified Online endpoints; Failed discovery and all unverified/offline peers remain blocked. Submission validates draft readiness and a live recipient/local identity. AppState stores a typed RequestState and an immutable Attempt snapshot, independently from TransferSession. An app-root effect dispatches blocking network I/O under the captured App owner. Clearing its command cannot dispose the network task. Double submission while Sending/Waiting is ignored. Failed retries reuse the same request ID within TTL.

The existing discovery HTTPS server registers incoming metadata in a bounded Inbox and emits a typed event. Its listener updates app-root NSH Signals and opens the global notice on any page without altering a local draft. Socket workers never manipulate UI Signals. Both network and UI queues have explicit bounds and expiry.

## Receiver role changes and notice ownership

A previous Accepted proposal/ApprovedTransfer summary does not block a later incoming request. can_accept_request guards actual Transferring/Paused sessions and outgoing Sending/Waiting states. Explicit acceptance of the new request clears the old outgoing state/attempt and opens the new receiving summary while retaining the local file draft. Incoming and outgoing NSH dialogs have separate identities; live incoming events take priority. An orphan/expired incoming ID cannot render an Idle/Accepted outgoing Close-only panel.

## Accepted transfer presentation

ApprovedTransfer retains the accepted immutable request, local role, history/Auto Finish preference snapshots and validated domain::transfer::Progress. Desktop and mobile share the device, aggregate-progress and virtual-file-row composition. The sender and receiver workers publish real byte progress through app::requests::apply_progress, which validates session identity, sequence, file IDs, monotonic byte counts and explicit completion. Acceptance initializes Preparing; only the transfer worker can advance byte progress.

Back preserves the session in Transfers overview; reopening details is explicit. Duplicate acceptance cannot reset it, and a genuinely transferring/paused/verifying session cannot be replaced by a new request. Done returns to Home after a terminal transfer. Pause/resume and per-file cancellation are not implemented by the current engine and must not be presented as enabled controls. See [transfer screen](../ui/transfer-screen.md) for behavior, verification and capability limits.

## Current scope

A real metadata request can reach a running peer and receive a received/duplicate ACK. The v2 control protocol records explicit receiver acceptance/rejection and token-scoped status/cancellation over the pinned TLS endpoint. Rejection restores the sender's Send button and preserves its draft; acceptance opens the shared send/receive screen on both peers. The accepted data plane streams file bytes, verifies BLAKE3, publishes the result, and records terminal history according to the per-session preference snapshot. The legacy simulated transfer helper remains isolated and has no production submit entry point. Manual Receive explains how incoming requests arrive; sample Accept/Decline screens have been removed.

Discovery advertises the persisted UUID/certificate identity and publishes a shared device snapshot. Quick Save for Favorites requires an exact UUID/fingerprint match. Require PIN uses a time-limited HMAC challenge; ordinary settings contain no plaintext PIN. Accepted sessions snapshot the validated receive destination, History preferences and Auto Finish preference. See [protocol](../protocol.md) for authorization, storage and remaining transfer limits.
