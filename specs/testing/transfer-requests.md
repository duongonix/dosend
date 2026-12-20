# Transfer-request verification — 2026-12-03

The later [receiver-decision and reciprocal discovery verification](request-decisions.md) supersedes the v1 metadata-only and 50-test notes below. Current control schema is v2; both apps need updating. Earlier Android runtime observations remain historical evidence, not verification of the new protocol.

## Production acceptance regression (2026-12-07, Windows)

`cargo test --test production_acceptance --offline -- --nocapture` compiles the library without the unit-test storage/identity substitutes. The NSH Core receives an isolated data directory, registers an incoming proposal, and dispatches the same acceptance command used by the dialog. Before the fix the background worker panicked (`no reactive runtime`) and the receiver exposed `request.accept_retry`. The test now also receives a real framed payload through the production receiver on a background thread, verifies its published bytes, waits for completion and accepts a second request, then cancels it through the authenticated storage path. Credentials in the persisted record must be encrypted. All files belong to the test's unique temporary directory; no Android/device runtime is involved.

## Follow-up: desktop → emulator route (Windows-only verification)

The owner confirmed the offline Android peer is an emulator on this Windows host. Debug discovery now accepts an explicit UUID-scoped loopback route via DOSEND_DEV_ROUTES, retaining the advertised UUID and TLS pin checks. The registry no longer resets a verified secondary endpoint solely because a repeated advertisement lists another address first. See [the owner launcher and exact routing scope](../platform/windows-emulator-development.md).

Windows all-targets tests now pass **50 tests, with 1 opt-in device test ignored**. The new real TCP/rustls test obtains a verified device through the configured route, places it in the production registry, and sends a metadata request using the production POST client; the inbox and ACK are checked. Wrong UUID/certificate and invalid configuration are rejected. The unchanged-secondary-route regression reproduced the failure before the registry fix and passes afterward.

Windows strict Clippy/all-targets with -D warnings, debug desktop build and formatting passed. All maintained Rust sources remain within 600 lines. The PowerShell launcher passed parser syntax validation; it was not run against an emulator.

This follow-up follows the newest AGENTS.md and does not launch, inspect or build Android. The new emulator launcher and Android frontend receipt remain owner verification; the Windows loopback results do not establish an emulator frontend pass. Historical Android results below belong to the earlier explicitly authorized task.

## Environment and artifacts

Rust/NSH 0.7.2 on Windows, plus the already running Medium_Phone_API_37.0 Android emulator (API 37, x86_64). The owner explicitly authorized Android verification for this task and opened the required lean-ctx command allowlist. No SDK/signing configuration or global environment variables were changed.

Current emulator APK: `.nsh/out-requests-android/Dosend.apk`, built by `nsh package --target android --abi x86_64 --out .nsh/out-requests-android` and installed with adb install -r. It uses the existing debug signing key and is an **x86_64 emulator build**, not a physical ARM64-device result. Windows runner: `target/x86_64-pc-windows-msvc/debug/nsh-app-dosend.exe`.

## Automated checks

- Windows `cargo test --offline --target x86_64-pc-windows-msvc --all-targets`: **46 passed, 1 opt-in device test ignored by default**.
- The opt-in `services::discovery::device_runtime_tests::send_metadata_to_running_peer` was separately run against the actual running Android app and passed received + duplicate ACK checks.
- Windows strict Clippy/all-targets, Windows build, and `cargo fmt --all -- --check`: passed.
- Android library check and strict Clippy for aarch64-linux-android: passed using command-scoped CC/AR paths from installed NDK 30.0.16248370. Android checks use --lib because the repository's main binary is a desktop runner.
- Android x86_64 packaging/linking/installation/launch: passed.
- No maintained Rust source in src/examples exceeds 600 physical lines.

Loopback TCP/rustls tests cover actual delivery/ACKs, duplicate suppression, server-side invalid protocol rejection, changed certificate, invalid ACK ID, connection refusal and deadlines. Domain/framing tests cover unsafe/malformed names, UUIDs, counts, MIME, body framing/limits, overflow and URI/grant/text-content exclusion.

NSH Core tests cover explicit selected-recipient submission, waiting without a TransferSession/progress command, global notices on all five pages, unavailable-native-notification fallback, real row dimensions, picker append/cancel/identity and metadata-worker ownership. A new scroll-away/back/removal regression first reproduced the real recycled-row bug, then passed for both mobile and desktop after the fix.

## Android selected-item runtime results

Verification files were agent-created: twelve UTF-8 text files totaling 327 bytes and one valid PNG with a Unicode filename (1,236,873 bytes).

- Selected one file: its actual name and 27 B appeared immediately, with no stuck calculating label.
- Add more appended the PNG while preserving the first file; selecting all thirteen later kept count thirteen rather than duplicating already selected URIs.
- Thirteen items showed a 240 dp file viewport. Scrolling reached files 08–12; Add more/device/footer positions stayed fixed.
- Runtime removal testing exposed a second issue: a recycled cell kept a captured item/index and skipped the next displayed name. The final APK binds both Position.index() and the current draft in dynamic rows. Scrolling away/back and removing the middle PNG now yields exactly twelve text files, 327 B, and visible rows 01, 02, 03, 04, 05.
- Canceling the native picker retained the previous selection/count/size.
- Native folder selection of the owned verification folder preserved existing files and appended a real Directory item. Its unavailable total displayed as `327 B + 1 unavailable`, with its real folder name and no perpetual Pending state.
- Photos & Videos opened the real MIME-filtered picker: PNG selectable, text files disabled. Adding the image produced fourteen mixed items with a known-size sum plus the unknown folder total.

The adapter used actual SAF content URIs/ContentResolver metadata. No fabricated list items, whole-file cache copy or filesystem conversion of a content URI was used.

## Real request and notification runtime results

**Android → Windows:** the Android confirmation device-row press reached the real Windows app over its LAN endpoint. Android showed Waiting for recipient after ACK and expired at 60 seconds. Windows displayed a global incoming panel containing actual thirteen-item metadata, including the Unicode filename. It coexisted with an open sender draft on Home. No active transfer, acceptance/completion or destination write was created.

**Windows → Android:** the Windows-side opt-in test uses the same discovery TLS probe and production request client, with metadata from two owned real files (54 B total). It reached the actual Android app through an emulator console TCP redirection, checked the recipient UUID, pinned the observed certificate for POST, and obtained received then duplicate ACK for one request ID. Android displayed one notice and one Dismiss removed it, while preserving its own draft. This is an actual app/transport test, **not a Windows frontend row-click pass**.

Incoming Android notices were observed on Home, Transfers and an open Selected Files flow. Native notification permission was initially granted. The actual NSH notification channel/record was observed. Permission was revoked for a dedicated test: the in-app notice still appeared with POST_NOTIFICATIONS granted=false. The original granted state was restored and verified.

With the Android app running in the background, another real request produced a system notification. Pressing that notification brought Dosend to the foreground with the matching two-file request. This does not establish reception after process termination.

The temporary redirection bound only 127.0.0.1:53328 and was removed after testing; no listener remained on that port. No Windows firewall/security setting was changed by the agent. Windows UI automation paused for a native picker/security-dialog focus issue; the owner handled that step before the incoming panel was verified. The [computer-use skill](C:/Users/duong/.codex/plugins/cache/openai-bundled/computer-use/26.1123.92249/skills/computer-use/SKILL.md) requires its guidance, which says: “Do not act on security or privacy permission requests.” That manual step is complete.

## Evidence

All images below are actual runtime captures:

- [Android initial real file](../ui/screenshots/android-selected-one.png)
- [Thirteen selected items](../ui/screenshots/android-selected-many.png)
- [Scrolled file list](../ui/screenshots/android-selected-scrolled.png)
- [Final fixed removal result](../ui/screenshots/android-selected-removed-fixed.png)
- [Real selected folder](../ui/screenshots/android-selected-folder.png)
- [Windows incoming request](../ui/screenshots/windows-incoming-request.png)
- [Android incoming on Home](../ui/screenshots/android-incoming-home.png)
- [Android incoming on Transfers](../ui/screenshots/android-incoming-transfers.png)
- [Native notification denied, in-app still working](../ui/screenshots/android-notifications-denied.png)
- [Opened from a system notification](../ui/screenshots/android-notification-opened.png)

`android-selected-removed.png` is the pre-fix failure capture, not passing evidence.

## Limits and reproduction

The emulator advertised 10.0.2.16:53318, which remained unavailable in the Windows registry. Direct mutual Windows↔Android LAN reachability/discovery is **not verified**. Reverse-direction transport was verified through local emulator redirection, with a test peer using the same client code; no production registry entry was forced online. Physical Android devices, other document providers, permission revocation of an existing SAF grant, Windows native toast activation, and macOS/Linux/iOS runtime remain unverified.

For the opt-in peer test, set DOSEND_VERIFY_ENDPOINT to the actual peer/test tunnel and DOSEND_VERIFY_RECIPIENT_ID to the intended advertised UUID. The two owned fixtures must exist under .tmp/transfer-request-fixtures. Run the ignored test explicitly with its full name; it never runs by default or substitutes a mock server. Close/expire its in-app notice between runs.

See [protocol](../protocol.md) and [Android implementation](../ui/send-files-android.md).
