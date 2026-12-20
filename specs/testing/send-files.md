# Send Files Testing

## Automated coverage

- Domain tests cover add/remove without modifying source bytes, Unicode display names, large and unknown-size aggregation, formatting/category mapping, and recipient/metadata validation.
- Metadata tests cover real file sizes, empty files, folder aggregation, duplicate identity, missing paths and safe terminal error states. UI unit tests keep the loading label only while metadata is pending and show a terminal unavailable label after failure. Each scan batch runs independently and has a 30-second terminal fallback.
- Three regression tests mount a Rust harness in NSH Core, run the production metadata dispatcher and blocking worker, dispose the picker-screen owner, and wait for terminal state. They verify a 1,536-byte file, a nested 3,072-byte folder, and a missing-file error; completion clears the busy state. All three reproduced persistent Pending with the previous effect-owned tasks, then passed after starting tasks under App's owner. Tokio is a development dependency only to provide NSH's blocking-worker runtime in these tests; the scanner and executor are real.
- Filesystem tests cover actual Unicode files, duplicate identity, empty files, multiple files with the same basename in separate directories, nested folder totals, and missing-path errors.
- Drop URI tests cover local file URLs with spaces and Unicode names, and reject malformed or non-file URLs.
- Mock transfer tests cover paused state, progress through completion, and cancelled state.
- Confirmation tests run state assertions within a real NSH Core component context. They cover English/Vietnamese labels for file/folder/text/mixed payloads, preserved user text, device reorder/disconnect, loading/error invalidation and immediate revalidation after removing the final Pending item.
- Four picker/dialog regressions click actual rendered NSH controls and answer the real FileRequest protocol in NSH Core using temporary files. They cover native cancellation during an open picker, append/cancel/duplicate/repeated Add more, preserved file IDs and recipient, idempotent flow opening, one retained modal ID with no entrance animation, and rendered scroll counts (one file: zero scroll views; thirteen files: exactly one file-list scroll view). Both the unguarded draft-clear failure and unconditional scrolling were reproduced before the fix.
- NSH UI test source covers the custom top-bar label, Transfers navigation, locale switching, all four content categories, removal of Continue, and direct Text & Clipboard navigation. The newly added category-flow test has not run yet.

## Commands and results

Windows checks completed:

- `cargo fmt --all` and `cargo fmt --all -- --check` — passed.
- `cargo check --target x86_64-pc-windows-msvc --offline` — passed.
- `cargo test --offline` — passed; 24 Rust tests, including three metadata runtime regressions, four confirmation/state tests and four picker/dialog regressions.
- `cargo test --offline runtime_tests -- --nocapture` — all three failed with the previous task ownership (Pending after 5 seconds), then passed with the fix.
- `cargo build --target x86_64-pc-windows-msvc --offline` — passed; refreshed the Windows executable.
- `cargo clippy --target x86_64-pc-windows-msvc --offline --all-targets -- -D warnings` — passed with no warnings.
- `nsh test --target windows` — the prior Windows run passed 2/2 tests before the category-flow test was added. The latest run was blocked before execution because lean-ctx's shell allowlist rejects `nsh`; the restriction was not bypassed. The current 3-test suite remains unverified.

The agent did not run Android, macOS, Linux, or iOS runtime checks. Those checks remain user-owned.

## Windows manual run

- The previous Windows native test host confirmed the custom top-bar label and Transfers navigation.
- The latest Windows binary was launched directly. The category cards showed no selected or active background, and clicking Files opened the native Windows picker.
- Metadata completion after selecting an item remains unverified: the picker opened in a personal Pictures folder, and Windows foreground input switched to the user's other apps before a test file was selected. No personal file was selected or inspected. Direct Explorer drop behavior also remains unverified.
- Simulated transfers neither transmit nor modify selected source file contents.

## Desktop confirmation revision

The Windows preview example was built and launched. Its screenshot overlapped a native file picker and the tool detected user input. The user chose to perform UI verification themselves; agent UI input stopped. No accepted screenshot is stored. Visual/DPI behavior, native picker completion and Explorer drops are unverified. The preview scenarios and exact screenshot handoff are in `specs/ui/screenshots/send-confirmation/README.md`.

## Other operating systems — user owned

The user verifies macOS, Linux, Android and iOS runtime behavior. On mobile, check native document/media selection, folder providers, item metadata, navigation, safe areas, keyboard/clipboard, incoming preview and simulated progress. The agent did not launch or inspect an Android emulator/device.
