# Verification

## UI refinement and app icon (2026-12-06)

- Windows checks passed: `cargo fmt --all -- --check`, `cargo check --workspace`, `cargo test --workspace` (70 passed, 1 ignored), strict all-targets Clippy, `nsh build --release`, and Windows package generation. The generated package contains `Dosend.exe`, the installer, and `nsh/icon.ico`; the ICO has 16, 20, 24, 32, 40, 48, 64 and 256 px layers. The production logo is byte-identical to `specs/images/logo.png`.
- A Windows screenshot attempt captured a non-target window. No click or other UI input was sent and no screenshot was retained; visual layout verification remains pending.
- Android build, emulator/device launch, and runtime/icon checks were not performed, following the current `AGENTS.md` rule.

## UI and discovery follow-up (2026-12-05)

- Applied the blue switch, 700 px desktop minimum width, black/white tab icons, revised Settings glyph and single-row right-aligned Language Select; discovery now refreshes mDNS automatically and recovers failed browse/server startup.
- Formatting, workspace check, workspace tests (66 passed, 1 ignored), strict Clippy and Windows packaging passed. Visual recheck was stopped after the Windows automation tool detected direct user input; no screenshot was captured for this follow-up. Android was not launched under the owner-directed platform rule.

## Whole-app Colorful Bento redesign (2026-12-05)

- Replaced the shared palette and refreshed the desktop/mobile app surfaces, dialogs, navigation and reusable components while preserving existing actions and localization. The retained promotional artwork is a decorative asset.
- `cargo fmt --all -- --check`, `cargo check --workspace`, `cargo test --workspace` (66 passed, 1 ignored), and `cargo clippy --workspace --all-targets -- -D warnings` passed. The Windows package and Android x86_64 APK both built.
- Visually inspected the Windows NSH runner at 1202 × 801: Home, Devices, Settings and the language dropdown. The packaged Android API 37 emulator app launched successfully; Home, Send Files categories, Text & Clipboard and Settings were inspected.
- This was a UI/runtime smoke review. File selection, transfer request/acceptance and peer interoperability were not exercised. Earlier dated entries below describe prior UI revisions and their verification scope.

## Reference analysis

- Inspected `specs/images/windows-ui.png`, `specs/images/android-ui.png`, and `specs/images/logo.png`.
- Measurements and visual notes are recorded in [send-files-reference-analysis.md](send-files-reference-analysis.md).

## Home screen redesign

- Inspected the combined desktop/mobile design at `specs/images/home.png` and added the implementation notes in [Home screen](home.md).
- `nsh package --target windows --out .nsh/out-home-win` succeeded. The packaged Windows app launched and was visually inspected at 1202 × 801. Bundled logo, hero image, and promotional artwork rendered in [desktop-home-en.jpg](screenshots/home/desktop-home-en.jpg).
- The live nearby-device section showed zero peers. Windows Defender Firewall asked to allow the app on public networks; the prompt was canceled. This run does not verify mDNS discovery or cross-platform discovery.
- Learn more opened the disclosure dialog; Dismiss hid the promotional card. `cargo test --offline --lib` passed all 32 tests. The workspace-wide `cargo test` was not rerun and retains the previously documented UUID mismatch while compiling the send-confirmation preview example.
- `nsh package --target android --abi x86_64 --out .nsh/out-home` succeeded after the final Home change. Android runtime and visual behavior for this redesign are intentionally unverified at the user's request; no emulator or device was launched.

## Windows

- NSH CLI: 0.7.2 (`0c29b5e`); project Rust dependencies use the matching 0.7.2 Native Shell version.
- `cargo fmt --all -- --check`, the Windows-targeted build/check, `cargo test --offline` (24 tests), and Windows-targeted Clippy passed; exact commands are in [send-files.md](../testing/send-files.md). Three NSH Core runtime regressions reproduce the old effect-ownership cancellation and pass with App-owned workers. These exercise real scanning and state transitions without automating the native OS picker.
- The prior `nsh test --target windows` run passed 2/2 tests before the latest category-flow assertion was added. The current 3-test suite was blocked before execution because lean-ctx's shell allowlist rejects `nsh`.
- The Windows main window uses NSH's hidden-title-bar mode and a custom 44 px Dosend top bar; the prior native host test confirmed its title label and Transfers navigation.
- The latest Windows binary was launched directly. Visual inspection confirmed category cards have no selected/active background, and clicking Files opens the native Windows picker.
- The metadata result after selecting a file remains unverified because the picker opened in a personal Pictures folder and Windows foreground input switched to the user's other apps before a test file was selected. No personal file was selected or inspected. Explorer drag-and-drop remains unverified.

## Desktop confirmation revision

- Inspected the upper-right dialog of `specs/images/send-files-flow.png`; implemented dimensions and colors are documented in [send-confirmation-dialog.md](send-confirmation-dialog.md).
- The isolated Windows preview built and launched. Capture overlapped a native picker; the tool reported “user input was detected in this window”. The user then explicitly chose to verify the interface themselves, so agent UI automation stopped.
- No accepted screenshot was saved and no visual-fidelity claim is made. The owner checks layout, native selection/drop, Add more/Remove, locales, resize/maximize and DPI. See [the screenshot handoff](screenshots/send-confirmation/README.md).
- State/label tests are automated; they do not substitute for OS visual checks.

## Other operating systems

- Android/iOS use mobile composition; macOS/Linux use desktop composition. Only the Windows Home runtime was verified in this redesign task.
- Per root `AGENTS.md` and `specs/AGENTS.md`, only Windows runtime was verified for the Home redesign. No Android emulator or device was launched for this change.

## Known differences and limits

- The Windows title bar is customized; native window controls remain in the custom chrome.
- Device discovery uses mDNS/DNS-SD, but cross-platform discovery was not verified in this Home redesign. Transfer progression remains simulated; there is no network transport or actual file transmission.
- Incoming transfer is an explicit mock preview, not a real request.
- Native picker and file-drop UI behaviors still require manual Windows interaction checks.
- macOS, Linux, Android and iOS native pickers, permissions, lifecycle and visual behavior still require user verification on each operating system.
