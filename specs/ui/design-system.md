# UI design system

## Colorful Bento palette

| Token | Value | Use |
| --- | --- | --- |
| Background | `#0B0B0B` | App canvas on desktop and mobile |
| Surface | `#191919` | Cards, lists, dialogs, and controls |
| Elevated | `#202020` | Dialog panels |
| Hover | `#232323` | Neutral hover surface |
| Lime | `#D1FF45` | Send, selected states, progress, and primary actions |
| Pink | `#FF4DB5` | Receive and media accents |
| Lavender | `#C4B0F5` | QR and text/clipboard accents |
| Orange | `#FF842D` | Network and folder accents |
| Electric blue | `#3035F5` | History, advertisement, secondary accent, and enabled switches |
| Primary text | `#F5F5EF` | Headings and filenames |
| Secondary text | `#C5C5C5` | Descriptions |
| Muted text | `#929292` | Metadata |
| Progress track | `#333333` | Transfer progress track |

The Colorful Bento palette supersedes the former blue-violet surface theme. UI cards use solid color blocks; decorative borders, shadows, and gradients are omitted. Existing advertisement illustrations remain as artwork.

## Type and spacing

- Desktop Home headline: 30 px bold; section titles: 16 px semibold; action labels: 14 px; descriptions: 12–14 px.
- Mobile Home actions: 17 px semibold; section titles: 16 px; shortcut labels: 11 px; device metadata: 11 px.
- Use 4–32 px spacing as needed for the composition. Desktop content padding is 28 px; mobile horizontal padding is 16 px.

## Shape and interaction

- Bento cards and dialogs use generous 24–32 px radii. Action buttons are pills; compact controls use round shapes.
- Dialog footer actions stay on one horizontal row aligned right on desktop and mobile. Buttons fit their own content with padding and never expand to fill the footer.
- Use clear focus and disabled states while keeping selection visible through a solid accent fill.
- The UI uses one consistent 1.8 px SVG stroke family with 14–22 px icons.
- Progress tracks use NSH `Progress`, styled with pill ends. Transfer action controls remain available in their current enabled or disabled state as defined by transfer behavior.
- Selected Files uses theme dimensions for mobile rows, icons, and Remove/Add touch targets; long lists scroll within the list area.
- Desktop navigation is a horizontal tab row below the custom top bar. Mobile navigation stays in a floating capsule at the bottom.

## Toast feedback

Toast messages wrap within the available width and may grow vertically. Long ASCII identifiers receive wrap opportunities while the accessibility label retains the original text.

- Transient errors, warnings, success results, and informational notices use the shared NSH toast stack anchored at the bottom right on desktop and mobile.
- Toasts use semantic accents and distinct icons: red alert triangle for errors, orange info mark for warnings, lime check for success, blue bell for information, and pink person for friend requests.
- Keep dialogs for user decisions and data entry, such as accepting a transfer or entering a PIN; report their validation and operation errors through the toast stack.
- The stack limits visible items to three and allows longer display for errors, warnings, and requests than for success and informational notices.

## Navigation and responsive page width

- Active navigation icons and labels use black; inactive navigation icons and labels use white on both desktop and mobile.
- History, Devices, Settings, and Transfers share a horizontally centered content container capped at 700 logical px. Their existing inner padding remains inside that cap; Home retains its prior width.
- The idle Transfers page uses only the centered localized empty-state label on the app canvas: `No active transfers` / `Không có phiên truyền file nào`.
