# UI components

| Dosend component/helper | NSH implementation | Responsibility |
| --- | --- | --- |
| `icon_button`, `action_card`, navigation items and file actions | `nsh_base::button()` with app styling and icon/text content | Accessible press handling, disabled/focus states and action callbacks |
| `transfer_actions` | Two `nsh_base::button()` controls | Shared Pause/Resume and Cancel actions |
| `settings_toggle` | `nsh_base::switch()` | Settings state with switch semantics |
| Language preference | `nsh_base::select()` | English / Tiếng Việt selection |
| Transfer progress | `nsh_base::progress()` | Determinate progress semantics with Dosend track/fill styling |
| Selected files and transfer queues | `nsh_core::element::virtual_list()` | Stable-key virtualized rows |
| Text fields | `nsh_core::element::input()` | Native text input, focus and keyboard behavior |
| Scrolling | `nsh_core::element::scroll()` | Native scroll behavior with app layout styling |
| Brand/icon artwork | NSH SVG image element and the Dosend outline icon set | Native rendering without emoji or WebView |
| Toast feedback | `nsh_base::toast_stack()`, `toast()`, and `ToastManager` | Shared bottom-right feedback with semantic colors/icons and friend-request actions |
| Dialogs, cards, badges, dividers | Compositions of NSH views, text and buttons | App-specific layouts not provided as a matching standalone primitive |

`nsh_base::button`, `switch`, `select`, and `progress` are headless semantic components: Dosend supplies the visual styles. Icon-only actions compose `Button` with an SVG icon and a translated accessibility label because NSH 0.7.2 does not export a separate IconButton component. See [component audit](component-audit.md) for source paths and platform findings.

The custom dialog surface stays as a Dosend composition because Send Files and preview dialogs contain app-specific multi-row content, native picker actions and a fixed visual treatment. The system `AlertDialog` is available for simple native alerts, but it does not represent these full-screen Send Files steps. Tooltip and badge components are not currently needed; visible labels or accessibility labels provide action names. Repeated fixture data remains isolated in `fixtures.rs`.
