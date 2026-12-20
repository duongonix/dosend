# Reference analysis

## Source screenshots inspected

- `specs/images/windows-ui.png` — 1200 × 870 px.
- `specs/images/android-ui.png` — 433 × 921 px, including the device frame.
- `specs/images/home.png` — latest combined Home design reference for desktop and mobile.
- `specs/images/logo.png` — 1536 × 1024 px with a centered app emblem and exterior glow.

The screenshots show QuickShare as placeholder branding and use Vietnamese UI copy. The app uses the Dosend name and logo while retaining the Vietnamese labels to stay close to the references.

## Windows composition

- Dark window surface with a title bar, approximately 48 px high. Dosend uses a custom Windows top bar per the user's request, replacing the reference's native title-bar styling.
- Fixed sidebar approximately 240 px wide, with a dark blue-gray surface and a subtle divider.
- Main content begins about 30 px inside the page and uses a 24 px section rhythm.
- Top hero occupies about 150 px: two-line heading and description on the left, connected laptop and phone illustration on the right.
- Three action cards are arranged in one row, each about 86 px high, with 14–16 px gaps.
- Nearby devices appear as three horizontal cards, approximately 82 px high.
- Active transfers use two rows in one shared surface, each with file identity, peer, progress, speed, percentage, and compact controls.
- Recent transfers use one compact row per file.
- Cards use 14–16 px corners, thin blue-gray borders, and modest surface contrast. The send action is the only large gradient surface.

## Android composition

- The reference device frame is illustrative; the app itself has a dark status area and a 56 px top bar.
- Two large actions form the first row, followed by four compact shortcuts for Devices, QR, History, and Settings.
- Nearby devices use full-width rows about 72 px high.
- Active transfers use a stacked card with a compact progress bar and touch-sized pause and cancel controls.
- Bottom navigation is fixed and contains Home, Transfers, and Me.
- Content scrolls above the bottom navigation. The implementation uses NSH safe-area padding around the native surface.

## Brand treatment

- Replace QuickShare wordmark and icon with Dosend.
- Keep the supplied blue-to-violet tile and white paper-plane/lightning emblem.
- `assets/brand/dosend-icon.png` is a square crop prepared from the supplied logo for app and launcher use.
- Use the same asset at small sizes in the desktop title bar and Android top bar without stretching.

## Reference-to-implementation decisions

- Use NSH's supported hidden title-bar mode for the custom Windows top bar; preserve native window controls and the reference's dark surface treatment.
- Use the current combined reference in `specs/images/home.png` for Home; see [Home screen](home.md) for composition and behavior.
- Use bundled hero and promotional image assets with native Rust views; retain inline SVGs for the outline icon family.
- Populate nearby devices from the live discovery snapshot and show the empty state when no devices have been found. Do not add demo peers as a production fallback.
- Keep the real file, folder, and text selection flow intact. Home no longer displays active or recent transfer previews; those remain on their existing pages.
- Keep the promotional card informational until a Pro offer exists; its dialog states that it starts no subscription and enables no features.

## Home reference

The latest reference pairs a wide desktop composition (custom title bar, sidebar, hero, three actions, nearby devices, and promotional banner) with a phone composition (brand bar, Send/Receive, four shortcuts, grouped nearby devices, promotional banner, and anchored bottom navigation). Both layouts use the same live device state and visual tokens. Home is scrollable when content exceeds the available viewport.
