# Send Files Reference Analysis

Reference: `specs/images/send-files-flow.png`. The reference combines desktop and mobile application captures in a presentation sheet; the sheet background, phone frames, connector arrows, and presentation shadows are not application UI.

## Desktop content selection

- Hierarchy: dimmed Dosend Home → centered elevated dialog → header, short instruction, two-by-two content grid, drop zone, inline feedback, footer actions.
- Target dialog: 464 × 566 logical pixels, within the supplied 440–480 × 550–590 range; 18–20 px radius, 1 px border, 18 px inset padding.
- Header: 34 px hit targets, 20 px semibold title, 14 px gap below the header.
- Grid: two equal columns, two equal rows; 124 px cards with 14 px radius, 14 px padding, and 10 px gaps.
- Drop zone: full dialog width, 112 px high, 14 px radius, muted border at rest, blue highlight during native file drag.
- Footer: right-aligned secondary Cancel action. Continue is removed; choosing Files, Folders or Photos & Videos opens the matching picker immediately, while Text & Clipboard opens its composer.

## Desktop selected items and recipients

- The same 464 × 566 dialog contains a back/title/close header, selected item count and total size, a bounded virtualized file list, Add more action, nearby-device rows, feedback, and Send/Cancel actions.
- Device rows are 56 px high with an outline device glyph, name/platform/address, and radio/check state. No recipient is selected until a user selects one or enters from a device card.
- File rows are compact, approximately 48 px high, with category icon, filename, metadata state/size, and remove action.

## Android compositions

- Send steps use full-screen mobile pages with safe-area padding and a fixed bottom action area. Content cards become full-width touch rows with a 50 px icon tile; recipient selection keeps its Send action anchored at the bottom.
- The Incoming Transfer page centers a 92 px sender icon, title and sender summary, then a grouped file preview, total row, save-location preview, and equal Decline/Accept actions.
- Transfer progress centers a 76 px send illustration and recipient summary, then an active-item card, 9 px progress bar, virtualized remaining queue, and Pause/Cancel actions.

## Shared visual tokens and spacing

- Existing theme tokens remain authoritative: background `#0C0D15`, surface `#171A29`, elevated surface `#1B1E2D`, border `#292D40`, selected surface `#20274A`, primary `#477BFF`, violet `#7955F8`, text `#F2F4FC`, secondary `#A1A7BC`, muted `#70778F`.
- Primary actions reuse the existing blue-to-violet SVG gradient. Send-specific selected states use a restrained blue border and tinted surface; there is no neon outer glow.
- Dialog titles are 20 px semibold, section headings 12–15 px semibold, body copy 11–13 px, and metadata 10–11 px. The established application font is reused.
- Shared gaps are 4–14 px depending on hierarchy. Lists use stable spacing and clipping-safe `min_w(0)` text containers for long filenames.

## Comparison status

Dimensions above are implementation targets derived from the supplied composite and prompt. Final fidelity is recorded in `specs/ui/verification.md` only after Windows screenshots are captured and compared; Android runtime comparison is reserved for the user.
