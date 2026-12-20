# Active file transfer screen

## Scope and composition

The current active-transfer design follows `specs/images/trans.png`. The source image is a visual reference only and remains unchanged; the screen is rendered from native Rust/NSH controls and inline vector artwork.

- Desktop keeps the custom title bar and horizontal navigation. The Transfers tab remains selected; no second page header or side navigation is added.
- Transfers content, including the accepted-session screen, is centered in a 700 logical px maximum-width area on desktop and remains full-width on narrow screens.
- With no accepted or active session, Transfers shows only the centered localized idle label (`No active transfers` / `Không có phiên truyền file nào`) on the app canvas.
- Mobile uses the Dosend brand header, a Back action that preserves the accepted session, and the existing safe-area flow without the regular Home navigation capsule.
- Both layouts use one neon-lime progress card for sending and receiving, a file list with live byte totals, and a fixed two-button action row. The list owns the scrolling viewport; the progress card and actions stay visible.
- Fourteen segmented blocks show the current aggregate progress. The card includes byte-weighted percentage, actual transferred/total bytes, and measured aggregate speed when the engine reports one.
- The byte total and speed sit slightly below the progress segments and stay on one horizontal row on mobile.
- `assets/transfer/rocket.svg` is the shared transparent black silhouette used on desktop and mobile. It points upper-right, has balanced fins, a cutout porthole that reveals the card beneath, a compact exhaust and two four-point sparkles. The decorative SVG has no gradient, filter, shadow or raster dependency.
- File rows use stable manifest IDs, type-colored icons, the actual filename and size, per-file progress, percentage/status and a lime completion mark. The list header shows the current aggregate bytes over the accepted request total.
- English and Vietnamese text is localized under `transfer_screen.*`. User-provided names and sizes remain data, not translated copy.

## Accepted session and progress binding

Approval creates a `Preparing` session only after the real metadata control-plane response succeeds. The sender and receiver retain the same request/session UUID and actual `TransferRequest`. File bytes are streamed by the transfer engine after acceptance. A valid, matching engine snapshot is applied on the UI thread through `app::requests::apply_progress`; stale sequences, foreign file IDs, byte regressions, invalid sizes and premature completion are rejected by `domain::transfer::Progress`.

Aggregate percentage is byte-weighted, uses wide arithmetic, remains below 100 until explicit successful completion, and is indeterminate for unknown totals. Byte totals and speed are derived only from accepted progress. Preparing/queued sessions show zero measured bytes and an unavailable speed; no fixture counters or timer drive the production screen.

Long lists use keyed NSH `VirtualList` rows. Only the list viewport scrolls, while the card and action row remain fixed. Progress changes update the hero, byte summary and visible rows without replacing the accepted request identity.

## Capability boundary

The file-content data plane is implemented, and progress and speed are based on transfer-engine updates. Pause/resume/cancel commands are not available yet, so those footer controls remain disabled. The UI never fabricates progress or completion.

## Verification

The accepted-screen regression exercises both desktop/mobile compositions, stable screen identity across progress updates, independent progress for 100 files, explicit completion and Done behavior. Current verification commands and runtime captures are recorded in `specs/progress.md` and the screenshots below.

### Windows and Android Emulator - 2026-12-05

The task explicitly authorized Windows and Android Emulator verification. Runtime screenshots from this pass:

- [Windows receiving transfer](screenshots/transfers/windows-preparing-receiver.png)
- [Android sending transfer](screenshots/transfers/android-preparing-sender.png)

The updated Android APK sent a real 20-byte text request to the updated Windows runner; Windows received the request and accepted it. Both apps opened the same Preparing session and showed the real 0 B / 20 B queued state. These screenshots show those accepted sessions, not synthetic progress. No Windows firewall exception was added. The existing engine limitation above applies. Android verification uses the x86_64 API 37 emulator; it does not establish physical-device, macOS, Linux or iOS behavior.

### Earlier acceptance verification — 2026-12-04

Earlier captures under `screenshots/transfer/` record the previous approved-screen composition. They remain historical evidence and are superseded visually by the 2026-12-05 design above. The earlier Android runtime verification exercised real SAF metadata selection, real request acceptance in both directions, matching session IDs and actual names/sizes; it did not transfer file bytes.
