# Native Shell Component Audit

## Version and sources inspected

Dosend uses NSH 0.7.2 (`nsh-core`, `nsh-base`, `nsh-platform-windows`; Cargo dependencies are pinned to 0.7.2). The version-matched `nsh-base-0.7.2` and `nsh-core-0.7.2` registry source and the official v0.7.2 documentation were checked. Native Shell owns native rendering and interaction; Dosend supplies the visual styles.

## Components

| API | Source | Variants / supported styling | Platform notes | Dosend use |
| --- | --- | --- | --- | --- |
| `nsh_base::button()` / `Button` | `nsh-base/src/button.rs` | App controls size, colors, active/hover/focus-visible styles; API supports disabled, selected, busy, accessibility label/hint, and hit slop. | Shared NSH base component; used in Windows and Android UI code. | Reused for icon actions, cards, navigation, file actions, dialog buttons and shared transfer actions. No standalone IconButton exists; icons compose inside Button. |
| `nsh_base::switch()` / `Switch` | `nsh-base/src/switch.rs` | App styles the switch and track/thumb separately; checked, disabled, active styles and accessibility state are supported. | Shared NSH base component. | Reused by settings toggles. |
| `nsh_base::select()` / `Select` | `nsh-base/src/select.rs` | Items, selected value, custom trigger, change handler and accessibility label. The trigger is app-styled. | NSH maps selection UI to its platform interaction. Android rendering remains user-verification only. | Reused for English / Tiếng Việt preference. |
| `nsh_base::progress()` / `Progress` | `nsh-base/src/progress.rs` | Determinate/indeterminate value, accessible progressbar role, value, label, and separate `track_style` / `indicator_style` plus classes. | Shared semantic progress element. | Reused for transfer bars with Dosend colors and rounded 6 px track/fill. |
| `nsh_core::element::virtual_list()` | `nsh-core/src/element/virtual_list.rs` | Stable keys, estimated row size and row gap; app composes each row. | Native scroll/virtualization primitives run on the NSH target. | Reused for Selected Files and transfer queues. |
| `nsh_core::element::scroll()` | `nsh-core/src/element/builder.rs` | App controls dimensions, padding, clipping and child layout; platform supplies scroll behavior. | Used on Windows and Android layouts. | Reused for screen and list scrolling. |
| `nsh_core::element::input()` | `nsh-core` element API | App can style size, border, placeholder and text; NSH supplies keyboard/focus behavior. | Native text input integration varies by platform. | Reused for search, address and text composition fields. |
| `nsh_core::element::svg()` | `nsh-core` image/SVG API | App supplies SVG source and layout size. | Rendered through NSH's native image path. | Reused for Dosend marks and outline icons. |
| `nsh_base::alert_dialog()` | `nsh-base/src/alert_dialog.rs` | Native alert/action sheet, title, description, up to three actions and optional input. | Uses each platform's alert presentation. | Available but not used for the full-screen Send Files flow or rich preview dialogs; those are multi-row app surfaces. |
| `nsh_base::tooltip()` | `nsh-base/src/tooltip.rs` | Text/child content with platform tooltip behavior. | Desktop shows on pointer rest; touch behavior is adapted by NSH. | Not added to actions that already have visible or accessibility labels. |
| `nsh_base::radio()` / `Radio` | `nsh-base/src/radio.rs` | Checked state, label, app styles and disabled state. | Shared base component. | Not used; the two-language preference uses Select. |

## Composed components and limits

- `Card`, `Badge`, `IconButton`, a general `ListItem`, `Skeleton`, and a free-standing separator are not exported as matching NSH 0.7.2 components. Dosend composes cards and status chips from `View`/`Text`; it uses `virtual_list` for row virtualization and a one-pixel view for dividers.
- Transfer progress previously used a hand-built track/fill. It now uses NSH `Progress` with supported app style hooks, so it retains the design and gains a screen-reader progressbar role/value.
- Custom window controls are not drawn by Dosend. `TitleBarStyle::Hidden` gives Dosend a custom 44 px top bar while NSH reserves native Windows caption-control hit targets and draws the controls in its Windows 11 style, including Snap-layout hit testing.
- Component runtime verification in this task was limited to Windows. No Android emulator or device was launched or inspected.
