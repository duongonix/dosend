# Windows UI

## Window shell

- The main window uses NSH 0.7.2 `TitleBarStyle::Hidden`; Dosend draws its own 44 px top bar with the logo and name. Windows' default title bar is not shown.
- NSH reserves the right side for native minimize, maximize/restore and close hit targets. Native resize borders, Windows 11 Snap layouts, maximize/restore behavior and `windowDrag` remain active. See [Windows title bar](windows-titlebar.md).
- The custom title bar's drag region is the content row only; the control strip is excluded using `title_bar().right`.
- Desktop windows enforce a 700 px minimum width.
- The top bar spans the window, with the logo and name at the left edge and the Info action just left of the native window controls. Navigation and main content use a centered maximum width of 800 logical px, filling available width when narrower. History, Devices, Settings, and Transfers retain their existing 700 px page-content limit.
- Devices places Add Device and Refresh together at the right of its heading. The refresh glyph is a two-arrow circular SVG, and both icon-only actions have accessible names and tooltips.
- `nsh.json` points to `assets/brand/dosend-icon.png`, a byte-identical production copy of the official `specs/images/logo.png`. NSH Windows packaging derives the runner icon from this square PNG and includes `nsh/icon.ico` in the package; the 0.7.2 packager emits 16, 20, 24, 32, 40, 48, 64, and 256 px layers.

## Navigation and content

- Navigation is a horizontal five-tab row beneath the custom top bar; the desktop shell has no sidebar. The selected tab icon is black, inactive tab icons are white, and the main pane scrolls independently.
- Settings uses the sliders outline icon. The Language label and NSH Select share one row, with the Select aligned to the right.
- Home starts with three quick actions and shows two permanent banners: local-network status and the Dosend Pro promotion. The selected tab and page use the current Colorful Bento tokens.
- Nearby-device rows appear in Devices and the send flow, backed by the live shared discovery registry. File/folder/text selection stays in the existing Send Files flow. Accepted transfer progress is bound to the real transfer engine; Pause/Resume/Stop remain disabled until those controls are implemented.
- Windows Home runtime was captured from the packaged runner at 1202 × 801; see [UI verification](verification.md) and [Home screen](home.md).

## File drop

- NSH `on_file_drop` is registered on the desktop shell and on full-window modal backdrops, including the Send Files flow. A drop over the title bar, navigation tabs, main content or an open dialog appends local file/folder paths.
- The Send Files drop-zone adds local drag-hover feedback; metadata work starts after paths enter the draft.
- Windows Explorer drag-and-drop remains pending direct manual verification because the app window was not exposed to UI automation in this run. Implementation and test limits are recorded in [file drag and drop](../features/drag-and-drop.md) and [UI verification](verification.md).
