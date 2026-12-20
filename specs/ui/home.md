# Home screen

## Design source

The owner's 2026-12-05 Colorful Bento redesign is the current visual source of truth and supersedes the older blue-violet palette and measurements. Desktop keeps the custom top bar and horizontal tabs; mobile keeps its brand header and floating capsule navigation. Both layouts use the same near-black canvas, solid accent cards, and permanent network and promotion banners. Scroll only where content exceeds the viewport.

## Desktop

- A 44 px custom topbar retains a compact 26 px logo, 16 px medium-weight Dosend name and native window controls. A 56 px horizontal NSH Tabs/Tab list beneath it contains Home, Transfers, History, Devices and Settings. It exposes selected-tab semantics and roving keyboard navigation. The selected tab uses the exact app background, with a 28 px rounded cap and 16 px concave feet joining the page; the surrounding rail uses the topbar surface. There is no selected border or underline. Hover and keyboard focus change label color while preserving the selected background. The sidebar and its status card are removed.
- The headline, supporting hero description and hero image are removed from desktop Home. The page begins with the three action cards.
- Three actions share one row: Send files opens the existing file/folder/text flow, Connect opens QR scanning and image selection, and Scan QR code opens the local QR display dialog. Incoming requests still arrive through the network listener.
- Home has no nearby-device list. The orange card is an NSH Carousel with three slides, each showing a centered message and an Advertisement badge at the upper left. Three dots below the card show the selected slide in orange and allow direct navigation. Native horizontal swiping, scrolling and keyboard navigation move between slides.
- The Dosend Pro card retains its artwork and Learn more action, with a Donate badge and support message. Feature bullets are removed. Learn more opens an informational dialog; donation processing is not connected.

## Mobile

- Home uses a 56 px brand-only top bar and retains the shared fixed Home / Transfers / Settings bottom navigation.
- Send and Connect are two 108 px cards. Devices, Scan QR, History, and Settings are four 72 px shortcuts.
- Home has no nearby-device list. The orange advertisement carousel and the compact Donate card are always present and have no dismiss controls. Safe-area padding and the anchored bottom bar remain in the mobile shell.

## State and boundaries

- Live device names/status/addresses remain in Devices and the send confirmation, backed by AppState.discovery. Home shows no device rows.
- The Home redesign does not change file/folder picking, text entry, drag-and-drop, app navigation state, or the existing send and receive flow handlers.
- Neither banner can be dismissed. The dismissal signal/handler and old Home nearby-list module have been removed. The AboutAdvertisement dialog still explains the placeholder offer.
- Real file transfer is outside this screen change and remains unimplemented.

## Historical tab verification — superseded 2026-12-05

The selected tab's fill exactly matches BACKGROUND (0x10111B), while the rail matches the topbar's SIDEBAR surface (0x1A1C2A). Its 48 px body uses 28 px top corners and native 16 px inverse rounded-corner overlays at the bottom edges. Inactive tab fills are transparent so they cannot cover the selected tab's decorative shoulders. The overlays ignore pointer input and are hidden from accessibility.

Windows native checks verified the first, middle and last tab. The selected cap merges into the page without an active border or underline. Keyboard focus colors the label cyan; Tab and Right navigation still work. No Canvas, SVG/raster asset or dependency was added. The mobile composition is unchanged.

Windows all-targets tests passed: 60 passed, 1 opt-in device test ignored. Strict Clippy and formatting passed. Captures:
- [Home / first tab](screenshots/windows-bubble-tabs-home-v4.jpg)
- [Middle tab](screenshots/windows-bubble-tabs-middle-v4.jpg)
- [Last tab with keyboard focus](screenshots/windows-bubble-tabs-last-v4.jpg)

Only Windows runtime was inspected; other platforms remain owner verification.

## Earlier desktop verification — 2026-12-03

Windows all-targets tests pass 60 tests with 1 opt-in device test ignored; strict Clippy and formatting pass. The native Windows verification example checked the new Home, all five navigation destinations (mouse and keyboard), the compact badge/button, Learn more's disclosure dialog, and reverse-direction request acceptance. [Current Home capture](screenshots/windows-desktop-tabs-home-v3.jpg). See [desktop/receiver follow-up](../testing/desktop-receive-tabs.md) for exact scope and evidence. Android runtime was not launched or inspected.

## Earlier verification

- Windows packaged runtime screenshot: [desktop-home-en.jpg](screenshots/home/desktop-home-en.jpg), captured at 1202 × 801. Bundled logo, hero and promotional artwork rendered. The live nearby list showed zero peers; this is not evidence of cross-device discovery.
- Windows `cargo test --offline --lib`: 32 passed. The packaged Windows runner built and launched; Learn more opened the disclosure dialog and Dismiss hid the promotion.
- Android x86_64 APK packaging succeeded. Runtime and visual behavior for this redesign remain unverified at the user's request; no Android emulator or device was launched.

See [responsive layout](responsive-layout.md), [reference analysis](reference-analysis.md), and [verification](verification.md) for shared layout and project test notes.
