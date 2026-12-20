# Progress

## Dosend Web phase 2 signaling and browser transfers (2026-12-19)

- Added persistent browser P-256 signing identity and WebRTC certificate registration with the existing Cloudflare Worker. REST requests are signed. WebSocket inbox authentication uses a short-lived, single-use ticket and does not place the long-lived session token in the URL.
- Connected browser presence and the existing friend system, including incoming and outgoing friend requests, acceptance, decline, cancellation, removal, blocking, favorites and online status.
- Added additive Worker support for version 3 WebRTC offer/answer signaling. The Worker validates SDP type, DataChannel media, setup role, description size and the registered certificate fingerprint. Native version 2 ICE routes remain supported.
- Added WebRTC DataChannel file transfers between compatible Dosend Web browsers. Transfers require receiver approval and a user-selected folder, stream bounded 12 KiB chunks with acknowledgements, validate safe relative paths, use collision-safe filenames, check incremental BLAKE3 hashes and abort incomplete open writers on failure or cancellation.
- Kept native Rust source and native runtime behavior unchanged. Native peers do not advertise the browser transfer capability, so the web UI excludes them as file-transfer targets. A native WebRTC adapter and web/native interoperability remain required before that capability can be advertised.
- Updated `specs/web-phase-2.md`, `specs/web-project.md` and `dosend-web/README.md` with protocol behavior, compatibility, privacy, verification and remaining work.
- Windows `npm run check` passed with zero diagnostics and `npm run build` passed. Worker `node --check src/index.mjs` passed and `node --test tests/*.test.mjs` passed 29/29, including version 2 ICE compatibility and version 3 capability gating.
- No two-browser transfer, Web-to-native transfer, production API request, deployment, Rust change or non-Windows runtime check was performed. WebRTC uses STUN-only connectivity, so direct connections may fail behind restrictive NAT or firewalls. The configured STUN service is contacted only when browser ICE gathering runs.

## Native WebRTC peer adapter (2026-12-19)

- Added `webrtc` 0.21.4 with Tokio and Ring features, plus the direct `async-trait` dependency. The peer adapter imports the native device's existing PKCS#8 key and registered certificate, verifies its SHA-256 fingerprint, and uses that certificate for DTLS.
- Added `src/services/discovery/webrtc.rs` with bounded offer/answer SDP validation, expected-peer fingerprint checks, completed ICE gathering, and the `dosend-transfer-v1` / `dosend-web-v1` ordered DataChannel. Peer sends are bounded to a 1 MiB send buffer.
- A Windows loopback peer test negotiated the two native peers with the registered identity certificate and exchanged a DataChannel text frame. No production signaling endpoint or external STUN server was used by this test.
- Existing native version 2 Cloudflare signaling and QUIC/TCP-TLS transfers were not changed. The adapter is not yet connected to Worker v3 request routing, receiver approval, or the file transfer/storage pipeline. Native peers continue to omit `webrtc-datachannel-v1`, and web/native file interoperability is not available yet.
- `cargo check --lib --offline` and `cargo fmt --all -- --check` passed. The full serial Rust library suite passed with 163 passed and 2 ignored. A prior parallel run had one existing QUIC port assertion fail; the test passed alone and in the serial suite. Strict Clippy with `-D warnings` reports nine diagnostics in existing discovery, request and toast code, with none in the adapter.
- The loopback adapter test opens the compatible native DataChannel and exchanges a text frame. It does not test file transfer or Worker v3 app integration. Android, macOS, Linux and iOS runtime behavior remain unverified.

## Dosend Web browser capability foundation (2026-12-19)

- Audited the current SvelteKit routes, native Rust identity/transport implementation, and Cloudflare Worker authentication/signaling source. Added a browser capability manager and retained the landing page, mobile/desktop app layout, bilingual strings, and local promotional carousel.
- Browser settings now contain local language and animation choices, independent sent/received history preferences, permission and capability status, quota and persistent-storage information, and PWA installation state. Unsupported native socket, discovery, filesystem, PIN, and operating-system controls are omitted.
- File selection and drop only retain `File` references in the current tab and display metadata. Clipboard read/write requires the relevant browser API. Preferences use local storage. History metadata uses bounded IndexedDB storage with individual removal and clear-history behavior. No file bytes are read or transferred.
- Added a PWA manifest and a versioned static application-shell service worker. Its cache excludes API/signaling and transfer paths. Brave exposed the install action. Offline shell behavior has not been manually verified.
- The audit found the Worker inbox currently expects signed custom request headers that browser WebSockets cannot set, and there is no short-lived browser ticket endpoint. Native direct transfer uses ICE with Quinn QUIC over UDP, not WebRTC. There is no shared browser/native WebRTC negotiation, peer-identity binding, or native WebRTC adapter. Device registration, friendships/presence, actual browser transfers, PIN, and BLAKE3 are therefore not implemented. No identity was registered, no production endpoint was called, and no service was deployed.
- Updated `specs/web-phase-2.md`, `specs/web-project.md`, and `dosend-web/README.md` with the capability matrix, actual scope, security findings, verification, and required follow-up stages.
- Windows `npm run check` and `npm run build` pass. Brave rendered Home, Settings, and History from the local production preview before the final carousel restoration. The existing dev tab then hot-reloaded the final Home and exposed its carousel in the accessibility tree. Automation could not reactivate that captured browser window for another production-preview inspection. No `npm test` script exists. No browser transfer, Worker test, Rust test, offline test, non-Windows browser, or WebRTC/native interop test was run.

## SvelteKit browser UI preview (2026-12-19)

- Kept the existing marketing landing page at `/` and moved it into a route group. Added a Svelte 5 UI preview at `/app/` with Home, Transfers, History, Devices, and Settings screens, responsive desktop/mobile navigation, local dialogs, search/filter controls, English and Vietnamese labels, and scoped styles.
- The preview starts empty. Development-only sample scenarios live in an isolated mock provider. Browser preferences store only language and animation settings. Real discovery, signaling, pairing, file transfer, device IDs, QR generation, PIN handling, and native filesystem settings remain unavailable. File selection is for local display metadata only.
- Compared the preview against current Windows native app structure and theme after confirming the old web demo image is stale. Visually inspected native Home, Transfers, and History. Devices and Settings were checked against native source because the isolated native run did not expose a targetable window. The browser preview was checked on desktop and at 390 × 844 CSS pixels, including English/Vietnamese settings and the synthetic nearby-device scenario.
- During the first native visual run, LocalAppData/WebView2 storage was not isolated and existing local History appeared. The app was immediately closed, the History was not changed intentionally, and no entries or names were copied into the web project. A second run used temporary APPDATA, LOCALAPPDATA, and WebView2 directories but exposed no targetable UI window. Both temporary profiles created for these checks were removed after confirming no Dosend process remained.
- Updated `specs/web-project.md` and `dosend-web/README.md` with route structure, scope, visual reference, privacy limits, and verification coverage. Final `npm run check` passed with zero errors and warnings. `npm run build` passed and emitted the landing route plus the `/app/` and four child routes. All 30 app source files are at or below 132 lines.

## Windows release package (2026-12-19)

- Built and packaged the native Windows release with `nsh build --release --out .nsh/out/windows` and `nsh package --target windows --out .nsh/out/windows`.
- Replaced the package in the stable output folder. `.nsh/out/windows/Dosend-setup.exe` is 15,862,522 bytes, `.nsh/out/windows/Dosend.zip` is 20,257,271 bytes, and the packaged runner `.nsh/out/windows/Dosend/Dosend.exe` is 45,301,248 bytes. The ZIP archive listing was validated.
- Setup SHA-256: `95F97EEFC2482ADF4C1271AD7D2D5A0DBB8BC02B49A6777A588E1AED48AAF172`. The installer is unsigned because no Windows signing certificate was supplied. The release package was built but not installed or launched.

## Remove NSH WebAssembly target and retired Firebase artifacts (2026-12-18)

- Removed the Rust WebAssembly app root, web-only service and AppState adapters, obsolete `src/web` Home UI, browser-only localization, `js-sys` dependency, Windows web-run script, and wasm linker configuration. The Rust app now has a native-only root. The separate SvelteKit product website remains.
- Removed repository-local Firebase project configuration and credential file, database-rule copies, the completed one-time import script, and the unused Worker Firebase helper. No remote Firebase database, deployed rules, Cloudflare resources, or credentials were changed. The only Firebase identifier remaining in app source is the legacy local Device ID store key used to preserve identities on existing installations.
- The native app's Cloudflare, UI, discovery, storage, security, and transfer implementations remain active. No transfer or rendering algorithm was changed because there was no measured bottleneck. Removing wasm-only files does not claim a native runtime speedup.
- Windows verification passed for `cargo fmt --all -- --check`, `cargo check --workspace --offline`, `cargo test --workspace --offline -- --test-threads=1` (161 unit tests passed, 2 ignored, plus the production-storage acceptance test), and `cargo clippy --workspace --all-targets --offline`. Clippy reports existing warnings in discovery, requests, QR, and toast code.
- Cloudflare Worker `node --check src/index.mjs` and `node --test tests/*.test.mjs` passed (22/22). Source-file line limits passed. `nsh run --target windows` rebuilt and started Dosend with a nonzero main window handle; the environment logged Cloudflare connection and Windows BLE availability warnings. The desktop inspection tool did not expose the native window for a screenshot.

## Cloudflare-only Internet backend migration (2026-12-15)

**Cutover status:** Cloudflare-only remote identity, friendship, presence, and signaling are deployed. The RFC 8445 ICE agent, consent freshness, ICE restart, and same-socket Quinn path are implemented; actual transfer across separate public networks remains unverified.

- Deployed Worker `dosend-signaling` version `4e727708-ab00-4486-9bb0-7924e13c6650` at `https://dosend-signaling.duongonixx.workers.dev`, bound to D1 `dosend-state` (`DB`) and SQLite Durable Object `SignalingState` (`STATE`). It provides authenticated, bounded, replay-safe ICE restart offer/answer signaling.
- Imported three validated Firebase devices and two reciprocal friendship rows into D1; no Auth UIDs, tokens, presence, inboxes, or private credentials were copied. D1 remains at 3 devices, 2 reciprocal rows, 0 blocks, 0 pending requests, and 1 migration marker after test cleanup.
- Independent P-256 challenge-response registration, immutable existing key bindings, opaque seven-day sessions, signed REST calls, replay prevention, WebSocket Hibernation inboxes, presence leases, friend requests, transfer decisions, and bounded candidate-event relay are implemented. File contents, PINs, private keys, local paths, and transfer progress are not sent to Cloudflare.
- Windows verification: after bounding the local remote-offer registry, `cargo fmt --all`, `cargo check --workspace --offline`, the full serial workspace suite (156 passed, 2 ignored, plus the production-storage acceptance test), and the focused ICE restart + re-nomination + exact nominated socket + 2 MiB QUIC/BLAKE3 transfer test all passed. Worker unit tests passed 22/22; Wrangler dry-run and deployment succeeded.
- `cargo check --workspace` passed. Strict Clippy (`cargo clippy --workspace --all-targets -- -D warnings`) still reports four style lints in `src/ui/dialogs/qr.rs` and `src/ui/toasts.rs` (two needless returns and two collapsible conditionals); those unrelated UI lines were not changed in this migration.
- Two sender-confirmation UI tests now wait for the prior fixture transfer to reach a terminal state before accepting another request. Their fake Android `content://` sources cannot be read on Windows; those UI checks verify the accepted screen/session, not successful file transfer.
- Rebuilt the latest Windows installer at `.nsh/out/windows/Dosend-setup.exe` after adding the local ICE offer TTL/cap. The previous UI inspection created a Dosend process and native window handle, but the computer-use surface could not enumerate or capture it; this newest package has not been UI-launched. Android and other non-Windows runtime checks were not performed under `AGENTS.md`.
- The app no longer imports Firebase runtime code. Firebase records, rules, historical Worker module/configuration, and the unused `FIREBASE_SERVICE_ACCOUNT_JSON` Worker Secret remain untouched for rollback until Windows runtime registration and direct cross-network P2P have been verified.
- Removed the unreferenced Firebase RTDB REST client, Firebase SSE decoder, and two Firebase Auth/Worker integration test files from the Rust tree. Renamed the active Cloudflare WebSocket event model from `SseEvent` to `InboxEvent`; the only remaining Firebase string in app Rust is the legacy local-store key used to preserve a previously assigned public Device ID.
- The application uses `rtc-ice` for RFC 8445 candidate checks, role conflict handling, nomination, RFC 7675 consent freshness, disconnect/failure detection, and ICE restart. `IceUdpSocket` routes STUN and QUIC over the same UDP socket; Quinn connects using the nominated local endpoint and remote candidate. Completed/cancelled transfers release local ICE state. Unconsumed in-memory remote offers expire after 90 seconds and the registry is capped at 128 entries.
- Fixed Cloudflare registration failing after server success: the local Device ID store used a dotted namespace, while the encrypted persistence layer permits only alphanumeric characters and hyphens. Changed it to `dosend-device-id-v1`; legacy Firebase-key migration remains supported.
- Fixed the Internet P2P sender's redundant direct TCP registration after an authenticated Cloudflare preview was accepted. The transfer now proceeds with the nominated ICE/QUIC route; direct TCP remains an optional early path and the PIN-gated direct challenge flow is unchanged.
- No real transfer between two separate public networks has been verified. Loopback proves ICE nomination, restart, same-socket routing, and file integrity, but not NAT traversal through independent routers. STUN-only direct connectivity can fail behind restrictive NAT/firewalls; TURN and relay are intentionally excluded.
- Android and other non-Windows runtime verification was not performed, per `AGENTS.md`. The owner must run the final transfer with a Windows build and a peer on an independently routed network before internet P2P can be called fully verified.

Entries below are chronological implementation history; this status supersedes conflicting earlier descriptions.

## P2P request dialog delivery and busy state (2026-12-14)

- The Firebase inbox parser already received transfer request and decision events, but the app never consumed the request command into its existing `Inbox`; the recipient therefore showed no approval dialog while the sender waited on a direct request/decision path that could time out.
- Connected Worker-authenticated metadata to the existing receiver dialog and Worker decision endpoint. The receiver creates only a local random preview token, never sends that token through Firebase, and merges the sender's real pinned QUIC request after approval. PIN-enabled requests continue through the direct challenge route without a preview.
- The sender now waits on the Worker accept/reject event after a transient direct request failure, retries direct registration after acceptance, and uses direct decision polling as a fallback when registration succeeded. Expiry cancels the Worker session and stale preview/decision state clears on network lifecycle changes. The P2P status text now says “waiting for recipient” during the current request rather than “another operation”.
- Fixed the Worker metadata path's invalid Unicode regular-expression escape, which caused `node --check` to fail and prevented a valid deployment. Deployed `dosend-signaling` version `f127c71a-35cf-4cff-88b5-1db3979c605b`.
- Windows `cargo fmt --all -- --check`, `cargo check --workspace`, `node --check src/index.mjs`, and Wrangler dry-run passed. Packaged the latest Windows build at `.nsh/out/windows/Dosend-setup.exe` and Android arm64 APK at `.nsh/out/android/Dosend.apk`; the APK uses the existing debug signing key for sideloading. No automated tests, Firebase live request, GUI runtime test, or Android/device test was run; the owner should verify the two-device P2P flow.

## Release stale Send P2P busy lock (2026-12-14)

- Approval now clears the request-submission state as the transfer session takes over; the active transfer session remains the concurrency lock until terminal progress.
- `ConnectionLost` is consistently terminal for progress updates, history handling, transfer dismissal, and the active-session gate. The Done action now appears for lost connections so the user can leave that session and start another send.
- Windows `cargo fmt --all -- --check` and `cargo check --workspace` passed. Packaged `.nsh/out/windows/Dosend-setup.exe`; automated tests and UI runtime verification were not run.

## Shared semantic toast feedback (2026-12-14)

- Routed network/Firebase, settings, PIN, friend actions, file picker, QR, transfer-request, incoming-request, and terminal transfer feedback through one Native Shell toast stack anchored bottom right.
- Toasts use distinct semantic icons and accent colors for errors, warnings, successes, information, and friend requests. Friend-request toasts remain clickable to open Devices → Friends; other notices are noninteractive.
- Removed duplicate inline error/notice text from send selection, PIN dialogs, incoming transfer dialog, Add Device dialog, settings banner, and QR/manual-connect status; progress indicators and dialogs requiring user input remain.
- Added success toasts for removing and blocking a friend, plus localized invalid device-name feedback in English and Vietnamese.
- `cargo fmt --all` and Windows `cargo check --workspace --offline` passed. No runtime UI session or non-Windows platform was tested.

## Preserve friend device names while offline (2026-12-14)

- The Worker now saves the display name from authenticated presence into the Worker-owned device registration, then uses that saved value in friend and friend-request lists when live presence expires or the peer is offline. Names are sanitized and bounded before persistence.
- Existing devices without a saved name acquire one on their next online presence heartbeat; offline clients continue to display “Dosend device” until then.
- `node --check` and Wrangler dry-run passed. Deployed Worker version `cb48a7ac-2e8f-4cfb-b521-d575444a0899` to `https://dosend-signaling.duongonixx.workers.dev`; no Windows app or Android runtime check was run.

## Folder transfer and control UI refinements (2026-12-14)

- Folder selection now expands into file payload entries with safe relative paths, bounded recursion/file counts, symlink and special-file rejection, collision-safe desktop publication, and nested Android SAF publication. Empty directories are omitted.
- QR scanning keeps the scanner dialog mounted while the native camera picker runs; successful scans transition to the device connection flow. The Add Friend dialog now has a single Send Invitation footer action and no body-level QR/send buttons.
- Audited interactive controls: buttons use Native Shell button components with content-fit sizing through padding; friend accept uses neon with dark text, decline/cancel uses red with white text, selected tabs retain a lighter same-hue hover, and select/input foreground/background contrast is explicit.
- Updated root `AGENTS.md`, protocol, architecture, and transfer-engine specs. Windows `cargo fmt --all` and `cargo check --lib --target x86_64-pc-windows-msvc` passed. Android device runtime and SAF compilation remain unverified per `AGENTS.md`.

## Clear stale Internet P2P invitations on launch (2026-12-14)

- Outgoing P2P request IDs are persisted locally before the signaling POST. When Dosend opens, it sends authenticated cancellations for any IDs left by a prior process, retries transient failures with backoff, and keeps Send P2P disabled until cleanup succeeds.
- Successful cancellation and terminal Worker responses clear their local cleanup records. Cancel/reject/expiry/acceptance transitions also update the in-app gate, so an unresolved stale request cannot be followed by a second invitation.
- No app-exit callback is required: launch cleanup also covers forced termination. Windows `cargo fmt --all`, offline workspace check, and package build passed; runtime cleanup against a stale live request still needs owner verification.

## Send P2P stuck busy state (2026-12-13)

- The Send P2P button set `RequestState::SendingRequest` from its reactive UI callback and spawned Firebase submission work under that callback's owner. Updating the state immediately rebuilt the button's dynamic subtree, which could cancel the task before it handled success/failure and clear the busy state.
- Captured the parent screen owner before creating the button's dynamic subtree and runs P2P submission under that stable owner, matching the friend-request action lifecycle fix. The existing request expiry and failure transitions can now complete and release the submission lock.
- Windows `cargo fmt --all` and `cargo check --workspace --offline` passed. Built the installer into the stable output `.nsh/out/windows/Dosend-setup.exe`; runtime reproduction still needs confirmation with this package.

## Windows Wi-Fi stability mitigation (2026-12-13)

- The owner confirmed Windows Wi-Fi remains stable when Dosend Network Server is stopped and lags when it is started. Source review found Windows Wi-Fi Direct publisher/discovery was started automatically with the network service; BLE bootstrap could then initiate Wi-Fi Direct negotiation with nearby peers.
- Windows Wi-Fi Direct is now opt-in in Settings → Network and defaults off. Enabling or disabling it restarts the service through the existing active-transfer confirmation flow. LAN mDNS, bounded UDP discovery, BLE discovery, and local file transfer remain available when Wi-Fi Direct is off.
- The mitigation is based on the confirmed correlation and source path; a runtime retest on the owner's Windows adapter is still needed to establish whether Wi-Fi Direct was the cause. Android and other OS runtime behavior remains owner-verified per `AGENTS.md`.

## Friend request decision progress recovery (2026-12-13)

- Friend-request failures were traced with Wrangler tail. The live decision POST reached the Worker and Durable Object returned 200, but the Worker replied 503 and logged `database_path_invalid`: accept tried to PATCH the RTDB root `dosend/v1`, while the path validator required a child path.
- Updated `databaseRequest` to permit exactly `dosend/v1` only for PATCH; all other RTDB paths retain the strict `/dosend/v1/` prefix and segment checks. Dry run passed and Worker version `4f38cfd9-9809-4698-b087-01d8b6ed65dd` is deployed. This also makes the already-decided request retryable: the Durable Object's duplicate-decision path resumes the RTDB writes.
- Also removed Tokio timeout use from the NSH executor task and attached accept/reject work to the stable Devices screen owner so list rerenders cannot cancel it. Windows `cargo check --workspace --offline` and package build passed. The owner retried the existing request after Worker deployment; Wrangler tail shows the decision POST and Durable Object returned 200, and the owner confirmed success.

## Phase 6 direct transfer, cancellation, and deployed Worker (2026-12-12)

- Connected Internet friend transfer requests to the existing direct QUIC request and file-transfer path while preserving receiver approval, PIN checks, the Unified Transfer Engine, recovery, and BLAKE3 verification. Sender and receiver both initiate direct QUIC traffic after Worker signaling using the Quinn endpoints that produced their STUN-reflexive mappings. Worker inbox acceptance/rejection/cancellation remains authenticated and state-bound.
- Added idempotent sender cancellation to the Worker, bounded session/request cleanup, and receiver-side handling for cancellation events that arrive before the local transfer request. Network Server Stop/Restart cancels tracked Internet requests and rejects stale async events. Send P2P also waits for a successfully published local presence before enabling.
- Fixed the returned QUIC HTTP response being dropped on stream cleanup by finishing the send stream. The Windows loopback route now completes a 2 MiB direct QUIC transfer and verifies its BLAKE3 digest.
- Deployed Worker version `cc36a8a6-0bbe-4f02-bd99-6bdcf94e78e4` after Wrangler dry-run. Firebase rules and secrets were not changed in this pass.
- Windows checks: `cargo fmt --all -- --check`, workspace offline check, strict all-target Clippy, and full offline workspace tests passed (159 library tests plus the production-storage acceptance test; 6 ignored). Worker Node tests passed (14/14). Live Firebase/Worker tests passed for anonymous Auth/refresh/cleanup, default-deny RTDB access, Firebase-token validation, challenge verification, invalid proof rejection, and challenge replay rejection; temporary Auth users were removed.
- A public Internet transfer between two registered devices was not available for this Windows verification. The QUIC/BLAKE3 transfer test uses loopback. Dosend attempts direct simultaneous QUIC connectivity from STUN server-reflexive candidates but does not implement a full RFC ICE nomination/checklist; restrictive NAT/firewall combinations can fail because TURN/relay is intentionally excluded. Android and other OS runtime checks remain with the owner.
- Updated `specs/networking/internet-p2p.md` and `specs/networking/firebase-setup.md` with current behavior and these verification limits. Built the Windows installer at `.nsh/out/windows/Dosend-setup.exe`, overwriting the stable Windows output as required.
- Fixed the crossed friend-request case surfaced as `incoming_request_pending` (and the reported `incoming_request_coming` spelling): Dosend now refreshes incoming requests and tells the user to accept or decline the existing request. It does not silently accept on the user's behalf. Windows regression test, workspace check, strict Clippy, formatting, and Worker tests passed; the Windows installer was rebuilt.

## Corrected independent registration and presence source status (2026-12-11)

- Supersedes the bootstrap/root/sponsor enrollment notes below. Current design registers each installation independently with its existing Dosend UUID and P-256 key; Firebase Auth is a replaceable session identity only after same-key proof. No root device, first-user setup code, sponsor enrollment, or public registry endpoint remains in the product flow.
- Worker registration now binds and verifies the P-256 public-key hash plus the existing TLS certificate fingerprint in the short-lived single-use challenge. Public Device IDs remain Worker-generated and reserved in Durable Object SQLite; UID/key/device-ID conflicts are rejected. Same-key Auth recovery preserves the original Device ID and clears old presence.
- Worker registration signature validation had a format mismatch: it decoded the stored hex public key as Base64. It now decodes the actual hex form. Reciprocal friendship insertion is one SQLite statement, Device ID collision/rebind tests were added, and pending requests are canceled on block.
- Added actual Quinn-socket STUN candidates to presence, serialized persistent presence generations, 20-second heartbeats, a bounded/reconnecting Firebase SSE listener, and cancellation with Network Server Stop/Restart. Outbound Quinn now reuses the registered listener endpoint so the advertised NAT mapping can be retained; Windows tests verify endpoint reuse and authenticated QUIC HTTP control. Friend state refreshes on inbox events. Incoming remote transfer requests still are not routed into the existing incoming approval/PIN dialog.
- Friend devices now carry a Worker-verified TLS certificate fingerprint distinct from the P-256 public-key hash. Friendship remains separate from transfer authorization. Local Send remains independent of Firebase.
- Worker tests: `node --test tests/*.test.mjs` passes 12/12, including scheduled Durable Object cleanup. Windows `cargo fmt --all -- --check`, `cargo check --workspace --offline`, `cargo clippy --workspace --all-targets --offline -- -D warnings`, and opt-in live Auth/RTDB/Worker checks pass. Full `cargo test --workspace --offline` passes: 147 unit tests plus the production-storage acceptance test; 6 tests are intentionally ignored. The loopback test now accurately covers TCP TLS with a small fixture; large segmented transfer and resume are covered separately. Maintained Rust/Worker source files are all at or below 600 lines.
- Wrangler authentication succeeded and corrected Worker version `5c4e675b-5d0a-48a1-b8bf-206f90560418` is deployed at `https://dosend-signaling.duongonixx.workers.dev`; `/healthz` reports `ready: true`. The old `DOSEND_BOOTSTRAP_TOKEN` secret was deleted; only `FIREBASE_SERVICE_ACCOUNT_JSON` remains. Durable Object alarms remove expired challenges, replay nonces, sessions/candidates, friend requests, and rate counters.
- Real Firebase checks passed: Anonymous Auth sign-in/refresh/cleanup; default-deny RTDB returned HTTP 401 for anonymous read, write, and inbox SSE; the Worker accepted the Firebase token for a registration challenge, rejected an invalid P-256 proof, and rejected challenge replay. Temporary Firebase accounts were deleted, and no device registration was committed by the Worker test.
- Direct ICE nomination, simultaneous UDP hole punching, remote request/accept/reject and candidate event consumption, QUIC-only control integration with the Unified Transfer Engine, and actual Internet file transfer/resume/BLAKE3 verification remain incomplete. Send P2P stays disabled. Windows is the only agent verification target; other platform runtime is owner-verified per `AGENTS.md`.

## Phase 6 trusted Worker and restricted Firebase rules (2026-12-11)

- Confirmed the main application remains at https://dosend.duongonixx.workers.dev; deployed signaling separately at https://dosend-signaling.duongonixx.workers.dev.
- Deployed RTDB rules with default-deny at root and access only for the Worker identity on the required /dosend/v1 paths. Preserved the former public-rules source and the preceding default-deny rules in separate backup files.
- Real post-deployment authorization test passed: an isolated Anonymous Auth installation received HTTP 401 for read, write, and inbox SSE. The temporary Firebase Auth account was deleted.
- Worker tests passed (5/5), Wrangler dry-run passed, and the bootstrap whitespace normalization was deployed. Wrangler confirms both required secret names exist; values were not read back.
- Windows `cargo fmt --all`, `cargo check --workspace --offline`, and strict all-target Clippy passed. Focused tests passed: bootstrap token handling 2/2 and Send P2P gating/i18n 4/4.
- Added the masked Settings → Network root bootstrap field, encrypted local one-time token storage, and Network Server lifecycle registration using the existing Firebase Auth client and Dosend P-256 identity. Live device registration is not yet verified. Presence, inbox handling, request UI, STUN/ICE, UDP hole punching, Quinn socket nomination and Internet file transfer remain incomplete; Send P2P stays disabled.
- Wrangler `whoami` confirmed the authenticated account. The first agent-side bootstrap upload attempt was blocked before execution by lean-ctx parsing; the owner then configured the token. A later secret-name check confirmed both Worker secrets, without reading either value. No Firebase Emulator or Android runtime check was used.

## Firebase Auth transport diagnosis (2026-12-11)

- The owner reported registration error `firebase_transport`. A real Windows integration test against the configured Firebase project successfully signed in anonymously, refreshed the ID token, and deleted its temporary account; Firebase Auth is enabled and reachable from the test process.
- Updated transport errors to distinguish timeout, connection/TLS/DNS, request, and interrupted-response failures without logging URLs, API keys, or tokens. Added English/Vietnamese user messages.
- Windows formatting, focused auth unit tests, workspace check, and packaging passed. New installer: `.nsh/out/windows/Dosend-setup.exe`. The in-app registration still needs one retry to reveal the specific failure category; live device registration remains unverified.

## Bootstrap registration error fix (2026-12-11)

- The owner reported `firebase_bootraps_invalid`. The repo did not contain that spelling; the app now trims surrounding whitespace when saving/loading the bootstrap token and maps bootstrap rejection/legacy typo codes to a localized message. Internal whitespace and invalid token lengths still fail validation.
- The Worker now trims outer line endings from both configured and presented bootstrap values and compares their SHA-256 hashes in constant time. Worker tests pass 5/5; `wrangler deploy --dry-run` passed and the fix was deployed to `dosend-signaling`.
- Windows `cargo fmt --all -- --check`, workspace check, strict Clippy and focused enrollment tests (3/3) pass. The latest Windows installer was built at `.nsh/out/windows/Dosend-setup.exe`. The owner still needs to confirm live registration status; direct Internet transfer remains incomplete.

## Phase 6 Firebase client and live security audit (2026-12-11)

- Added the supplied asia-southeast1 Realtime Database URL to `firebase.md` and a validated central `FirebaseConfig`. Implemented bounded HTTPS Auth and RTDB REST operations, token refresh with encrypted local persistence through the existing transfer store, a bounded SSE decoder, and a worker tied to Network Server Running/Stop/Restart. The worker verifies the existing local Dosend UID and cancels stale requests with its owning worker.
- Live Firebase Anonymous Auth signup, ID-token refresh, and temporary-account deletion passed. A separate isolated production SSE test delivered one random probe event; it then deleted and verified the test record and deleted the temporary account.
- The first live authorization audit found unregistered Anonymous Auth users could read, write, and subscribe to tested Dosend RTDB paths. A shallow root read found no data branches; the previous root-wide grants were backed up to `firebase/database.rules.backup.json`, then replaced with default-deny rules in `firebase/database.rules.json`. Live readback matched. Follow-up production tests returned HTTP 401 for unregistered read, write, and inbox SSE, and the temporary test account was deleted. The runtime remains gated before inbox access; no emulator was used.
- This earlier client milestone had no active device registration. Registration is now wired through the Network Server lifecycle, but live enrollment is unverified; presence, request/accept/reject UI, ICE/STUN/hole punching, Internet QUIC route nomination, and Internet file transfer remain incomplete. See `specs/networking/internet-p2p.md` for current status.
- This Windows pass reran real Firebase Anonymous Auth + refresh + test-account deletion (1/1) and the isolated unauthorized read/write/inbox SSE checks (1/1); all returned HTTP 401 as required and temporary auth/data were cleaned. The earlier pre-hardening SSE-delivery test remains historical. No Android emulator/device was inspected; non-Windows runtime remains owner-verified under `AGENTS.md`.

## Android camera request compile fix (2026-12-11)

- Fixed the Android/iOS camera path failing with Rust E0639: `nsh-extra 0.7.2` marks `PhotoRequest` as `non_exhaustive`, so callers must start from `PhotoRequest::default()` and set the public `max_dimension` field instead of using a struct literal.
- Windows `cargo fmt --all`, `cargo check --workspace`, and strict all-target Clippy pass. The Android target was not rebuilt and no emulator/device was launched, per the Windows-only verification rule; the owner should rerun the Android build.

## Send summary and file icon styling (2026-12-11)

- Desktop and mobile send actions now use the localized label “Send” regardless of selected file count. The selected-item summary puts file/folder counts before total size, for example “14 tệp • 10MB”, and keeps “Selected Items” as the mobile heading.
- File and folder glyphs in selected-item, approved-transfer and History lists now use the orange accent on both layouts.
- Windows `cargo fmt --all`, `cargo check --workspace` and strict `cargo clippy --workspace --all-targets -- -D warnings` pass. Tests were not run; UI screenshots and non-Windows runtime checks remain owner verification.

## Stable local device profile (2026-12-11)

- App startup now creates or loads one local profile containing a UUIDv4 UID, OS-based device name, platform, and device kind. The UUID is shared with the authenticated discovery identity, and the visible default name uses its first eight characters.
- Existing installs reuse the previous network UUID and saved device name; renaming updates the profile while preserving its UID. The profile is stored under `dosend.device_profile.v1` in NSH local storage.
- Windows `cargo fmt --all`, `cargo check --workspace`, and strict `cargo clippy --workspace --all-targets -- -D warnings` pass. Tests were not run. Runtime verification on other operating systems remains with the owner.

## Shared device tabs (2026-12-11)

- Replaced the Devices page's separate nearby and QR-connected sections with History-style Recent, Connected, and Favorites tabs. Reused the same tab strip and grouping helper in the desktop send dialog and mobile recipient screen.
- Recent lists currently discovered peers excluding QR-verified entries; Connected lists peers verified by QR; Favorites lists saved identities with persisted display metadata. Recipient rows remain disabled unless discovery verifies the exact saved fingerprint on an available route. Old favorites deserialize with safe defaults.
- Windows `cargo fmt`, workspace check and strict all-target Clippy pass. UI screenshots and non-Windows runtime remain owner verification.

## Dialog footer sizing and alignment (2026-12-10)

- Added the shared mobile/desktop dialog-footer rule to `AGENTS.md`: all actions stay in one horizontal row at the right, with each button sized to its content and padding.
- Removed expanding and fixed button widths from the app-info, QR scanner, incoming/outgoing request, and desktop send-confirmation dialogs. The common dialog footer and QR-only footer now explicitly occupy the dialog width and align actions right.
- Extended the existing Windows receiver-footer layout test to check content-sized widths and right alignment; Windows formatting, workspace check, and strict all-target Clippy pass. Visual review on a running window and non-Windows runtime verification remain with the owner.

## Neon transfer card and QR connection entry (2026-12-10)

- The approved transfer hero now uses the same solid neon-lime background on desktop and mobile for both sending and receiving; its dark text and progress blocks retain contrast.
- Home Scan QR keeps the local-code dialog. The former Receive card is now Connect: it opens a scanner dialog with a system-camera action on Android/iOS and a single-image picker. The desktop camera action is disabled because NSH Extra 0.7.2 has no desktop camera implementation. Verified QR peers appear in a separate Devices section; authentication still uses the existing TLS fingerprint and one-use token checks.
- `nsh.json` now declares app version 0.1.0 and build 3 so the Android version code can advance despite the display version change. The existing icon source is the approved black paper airplane and lightning bolt on neon lime for both NSH launchers.
- Removed nine unreferenced PNG assets (about 9.7 MB of source files) and all 25 obsolete `.nsh/out-*` package folders. Preserved NSH working caches and kept Windows packages under `.nsh/out/windows`. Updated the MSIX helper's default output and the per-OS overwrite rule in AGENTS.md.
- Windows `cargo check --workspace`, `cargo fmt --all -- --check`, strict `cargo clippy --workspace --all-targets -- -D warnings`, the focused QR image-decoding test, and `nsh package --target windows --out .nsh/out/windows` pass. The package manifest reports version 0.1.0; the generated installer is `.nsh/out/windows/Dosend-setup.exe`. The full Windows test run had 130 passing, 3 failing and 2 ignored tests: UDP port 53319 was already in use, while the receiver-footer assertion and a QUIC `ConnectionLost` test were documented pre-existing failures. Android/iOS camera and all non-Windows runtime behavior remain owner verification. The owner previously chose to inspect the app UI, so this pass did not operate their desktop window or capture a new screenshot.

## Native discovery and Windows MSIX groundwork (2026-12-07)

- Added a shared BLE beacon/bootstrap codec with a rotating temporary identifier, bounded metadata, local-only endpoint validation, MTU-aware fragmentation and English/Vietnamese connection-method labels. This remains protocol groundwork: no operating-system advertiser, scanner, GATT endpoint or Wi-Fi Direct adapter is wired into production discovery.
- The owner approved MSIX packaging. Added a repeatable NSH 0.7.2 + MakeAppx script, package identity and `bluetooth`/`proximity` manifest capabilities. It produced `.nsh/out-msix/Dosend.msix`; the manifest identity and capabilities were inspected. The package is unsigned and was not installed. Distribution outside Microsoft Store needs a trusted certificate matching the configured publisher.
- Windows `cargo check` passes without warnings. The full `cargo test --lib` run had 121 tests: 118 passed, 2 failed (the receiver-footer UI assertion and a QUIC `ConnectionLost` integration test), and 1 was ignored. After adding two focused regression tests, the BLE suite passed (5/5) and route ranking passed (3/3). No BLE/Wi-Fi Direct hardware or Android device/emulator was used.

## Windows-to-Android emulator transfer and window size (2026-12-07)

- Fixed the Windows emulator route failing during transport negotiation: the script forwards Android TCP 53318 to an arbitrary Windows loopback port, while the Android capability response advertises its guest TCP port. For authenticated loopback routes the client now allows that port alias, still validates peer UUID and TLS pin, and selects TCP/TLS because the script does not forward UDP/QUIC. Normal non-loopback routes retain strict advertised-port matching; explicit QUIC remains strict.
- Updated the Windows runner and nsh.json default window size to 800 × 800 points.
- Windows checks passed: `cargo fmt --all -- --check`, `cargo check --workspace --offline`, `cargo clippy --workspace --all-targets --offline -- -D warnings`, and `cargo build --offline`. The emulator route and cross-device transfer were not runtime-verified; no Android emulator/device was launched or inspected.

## Confirmed acceptance regression in production persistence (2026-12-07)

- Reproduced the receiver's post-Accept failure with a Windows integration test that compiles the service in production mode. Both outgoing-session restoration and incoming acceptance panicked with NSH's `no reactive runtime` error: the resume store called engine-thread-only `Storage`/identity APIs from background workers. The acceptance worker failure was translated to `Busy`; the panic also poisoned its locks. Earlier progress/acceptance guards did not address this cause.
- Capture the data directory, identity and encryption key on the engine thread. Session workers now use a bounded AES-GCM file store in the app-private data directory, committing the encrypted record and index together through an exclusive temporary file, sync and atomic rename. Existing encrypted NSH session records are captured for migration; new writes use the native store. Source references and response tokens remain encrypted.
- Removed the speculative 250 ms progress-registry reconciliation loop added in the prior attempt; progress remains event-driven. Failed acceptance workers now report storage failure instead of claiming that another request is processing.
- The Windows production regression failed before the fix and passed afterward (1 test). It accepts an incoming request, receives and publishes the actual fixture payload on a background thread, verifies its bytes and encrypted session credentials, then accepts a second request and cancels it. Formatting, `cargo check --workspace --offline`, `cargo build --offline` and strict all-target Clippy passed. All changed sources are under 600 physical lines (largest: 540). Full-workspace test execution was rejected by automatic approval review as beyond the owner's specific regression-test approval; it was not run. Non-Windows runtime behavior remains owner verification.

## Acceptance flow reliability and Windows shell refinements (2026-12-07)

- Incoming request acceptance now guards against duplicate responses and background expiry cleanup while the decision is being committed. Recoverable acceptance errors remain visible in the dialog with localized messages instead of dismissing silently.
- Fixed a source of permanently active transfer state: the bounded progress queue previously discarded snapshots on overflow, including terminal states. It now evicts stale cumulative snapshots to retain the latest event; fallback failures also advance from the current sequence, and no longer overwrite engine failures with sequence 1.
- Fixed the Phase 5 segmented receive failure path: non-retryable failures now publish a terminal failed snapshot, while route timeouts and in-progress parallel finalization remain retryable. A 250 ms registry reconciliation workaround was subsequently removed after the production persistence regression was reproduced and fixed above.
- Current Windows validation passed: `cargo fmt --all -- --check` and `cargo check --workspace --offline`. Runtime transfer behavior was not exercised in this pass; no Android emulator/device was used.
- At this point the Windows launch default was 800 × 720 points at the top-left, with saved bounds disabled; it was later updated to 800 × 800 in the section above. The custom topbar has an app-info action immediately before the native window controls.
- Device rows now show the device name and localized connection type; platform/IP details were removed. All input placeholders use the gray-white secondary text color, and desktop Add more files uses the neon-green accent.
- `cargo fmt --all` and `cargo check --workspace` passed on Windows. The Windows runner started, but Computer Use could not activate its window after one recovery attempt; stopping the NSH development session then emitted a reactive-runtime panic, so visual UI remains unverified. No Android, macOS, Linux or iOS runtime check was run.
- Two pre-existing source files remain slightly over the 600-line hard limit (`src/services/discovery/tls.rs`: 605; `src/ui/screens/devices.rs`: 603); this task did not touch or expand them.

## Unified verified routes and automatic failover (2026-12-07)

- Discovery now stores up to eight TLS-verified local-network endpoints under one device UUID/fingerprint, ranks them by measured identity-probe latency and keeps candidates separate from TCP/QUIC transport. A route tag says only “Local network”; Wi-Fi/Ethernet cannot be inferred, and Wi-Fi Direct/BLE remain unimplemented.
- Metadata requests try another verified endpoint only on timeout/unreachable errors. Interrupted transfers reconnect with the same request ID and response token, then consult the receiver's accepted-session and durable segment checkpoints. Security, identity, protocol and integrity errors fail closed; retries remain capped at five.
- Added registry tests for same-device grouping, provider removal, conflicting fingerprints, same-name distinct devices and unverified-route exclusion; candidate ranking tests; and a real TLS segmented-transfer fault test that drops a connection on one loopback port, resumes through a second port sharing receiver state, then verifies final BLAKE3.
- The first full-suite run exposed a secondary-route regression: an invalid advertised port 0 kept triggering probe work. Registry observations now exclude zero-port candidates; the regression test and subsequent complete suite pass.
- Windows checks passed: cargo fmt --all -- --check, cargo check --workspace --offline, cargo test --workspace --offline (116 passed, 1 ignored), strict all-target Clippy, and the 600-line scan. No Android, macOS, Linux or iOS build/runtime check was run.
- The Windows app opened and its accessibility tree was readable, but screenshot capture rendered a uniform gray surface and the UI helper could not reactivate the window. Device-route tags therefore remain visually unverified, and no online peer was available to exercise them. The app process started for this check was stopped afterward.
- The failover integration test uses only 127.0.0.1 listeners. It validates endpoint switching with one receiver identity, not failover across physical Wi-Fi/Ethernet interfaces or cross-device LAN conditions. QUIC↔TCP interruption recovery remains untested.

## Phase 5 QUIC transport and preference (2026-12-07)

- Added Quinn 0.11 with a TLS 1.3 QUIC endpoint, ALPN `dosend-quic/1`, SHA-256 peer certificate pinning, client identity certificate, no 0-RTT, and bounded connection/stream/window/idle limits. The listener binds per active interface and advertises its actual UDP port only when ready; QUIC startup failure preserves TCP/TLS availability.
- Added the authenticated `/v1/transport/capabilities` exchange to automatic selection and TCP/TLS-only or QUIC-only Settings. Legacy peers without the route remain on TCP/TLS. Automatic mode falls back only for ordinary QUIC connectivity failures; certificate and protocol validation errors fail closed.
- The existing request, batch, segment, authorization, receiver storage, and BLAKE3 paths are reused over QUIC. Parallel segmented uploads now open multiplexed QUIC streams and use the same persisted checkpoints. A Windows loopback end-to-end test verifies a real 128 MiB received file by its BLAKE3 hash and allows only the two TCP control connections, proving file payload did not fall back to TCP.
- Added English/Vietnamese transport setting and unavailable-transport error strings and updated networking/transfer specifications. The active Rust source line limit remains 600 lines.
- Audited the Android and Windows public Wi-Fi Direct/BLE prerequisites in `specs/networking/native-discovery-prerequisites.md`; the current app has no native lifecycle/capability bridge for them, so no fake provider is registered or advertised.
- Windows verification passed: `cargo build --offline`, `cargo test --offline` (110 passed, 1 ignored), `cargo clippy --workspace --all-targets --offline -- -D warnings`, `cargo fmt --all -- --check`, and the 600-line source limit scan. The settings tab appeared in the accessibility tree, but the Windows capture rendered uniformly gray and the UI automation helper could not reactivate the app, so the new select's visual/interaction behavior is not verified.
- Phase 5 remains partial: Wi-Fi Direct and BLE adapters/bootstrap are not implemented; transport racing, live connection diagnostics, forced-mode recovery behavior, cross-transport interruption testing, and benchmark/performance measurements remain outstanding. No Android, iOS, macOS, or Linux build/runtime check was run; no emulator/device was inspected or launched.

## Phase 5 transport capability negotiation foundation — initial milestone (2026-12-07)

- Added `GET /v1/transport/capabilities`, served over the existing TLS 1.3 endpoint. The response binds the advertised transport set to the peer UUID and the actual TCP listener port; clients already pin the certificate and reject mismatched UUIDs, ports, versions, duplicate transports, and invalid QUIC port claims.
- Added a shared selection policy: Automatic prefers QUIC only when it is locally available and both peers advertise it; otherwise it uses mutually supported TCP/TLS. Legacy peers that lack the endpoint continue over TCP/TLS. The current runtime advertises TCP/TLS only because a QUIC listener/client is not implemented.
- Added Windows loopback TLS coverage for the capability endpoint and legacy 404 fallback, plus policy validation tests. Windows checks passed: `cargo fmt --all -- --check`, `cargo test --offline` (107 passed, 1 ignored), and `cargo clippy --workspace --all-targets --offline -- -D warnings`. The largest maintained Rust source is 599 lines. No Android build/emulator/device was used.
- Phase 5 remains incomplete: QUIC data transport, transport settings and fallback/resume, BLE discovery/bootstrap, Wi-Fi Direct platform adapters, connection progress UI and physical interoperability are not implemented. No Android emulator/device was used; only Windows verification is permitted by `AGENTS.md`.

## Advanced LAN discovery and transfer implementation (2026-12-07)

- Discovery now supports mDNS, bounded UDP fallback, private/link-local IPv4 and scoped IPv6 endpoints, interface refresh, and expiring QR pairing verified against UUID and TLS certificate fingerprint. Windows real-TLS loopback tests use the production verifier; other platform runtime behavior remains owner verification. QR image scan works; live Android camera scanning remains outstanding.
- Transfer now negotiates capability-gated HTTP/1.1 keep-alive pooling, batches small files (up to 128 items / 16 MiB), and uses bounded adaptive worker and buffer pools. Files at least 128 MiB use 16 MiB parallel segments with per-segment hashes, durable sidecar checkpoints, restore-time rehash, and whole-file verification before publication.
- Sender and receiver persist encrypted recovery records in local NSH storage. The sender retries transient failures up to five times with jittered backoff, queries receiver session status, and skips confirmed completed files. Interrupted sessions can be resumed after restart.
- Fixed a regression where the retry wrapper discarded the pooled TLS connection before every work item. It now retains the connection on the first attempt and reconnects only when retrying. Incoming Reject is synchronous again, so the dialog dismisses immediately without scheduling needless storage work.
- Added a reproducible Windows loopback benchmark mode. One run reported 123.54 MiB/s for 20 × 300 KiB files over five sockets and 268.69 MiB/s for a sparse 128 MiB segmented file over six sockets. No pre-change baseline or real-LAN benchmark was captured; these are single-run loopback observations. See `specs/testing/transfer-performance.md`.
- Directory sending, live Android camera scanning, active-transfer pause/resume controls, and user-initiated cancellation remain outstanding. Android, iOS, macOS and Linux runtime behavior is not verified by the agent under `AGENTS.md`.
- Windows verification passed: `cargo fmt --all -- --check`, `cargo test --workspace --offline` (101 passed, 1 ignored), and `cargo clippy --workspace --all-targets --offline -- -D warnings`. Focused real-TLS checks cover pooling across twenty files, 128 MiB segment recovery, retry after transient receiver rejection, restored checkpoints, encrypted recovery records, and immediate incoming-request rejection. The largest maintained Rust source is 596 lines. No Android build or emulator/device verification was performed.

## PIN dialog translations and input placeholder (2026-12-06)

- Added English and Vietnamese strings for the PIN-required title, description, verification action, entry placeholder and rate-limit error so the sender dialog no longer displays raw `request.*` keys.
- Set PIN input placeholder text to white in the shared input component used on desktop and mobile.
- Windows verification passed: `cargo fmt --all -- --check` and `cargo check --workspace --offline`. Android was not checked per `AGENTS.md`.

## Sender PIN challenge visibility (2026-12-06)

- The shared dialog layer now reactively renders from the current dialog state, so a PIN challenge received after Send opens the sender PIN dialog on desktop and mobile. The mobile app keeps this layer mounted alongside the send flow.
- The regression check exercises `show_sender_pin_challenge` and confirms both the waiting-for-PIN state and mounted dialog on desktop and mobile. The recipient receives its approval prompt after the sender submits a valid PIN.
- Windows verification passed: `cargo fmt --all -- --check`, `cargo check --workspace --offline`, `cargo test --workspace --offline` (79 passed, 1 ignored), and `cargo clippy --workspace --all-targets --offline -- -D warnings`. No Android build/device verification was performed, per `AGENTS.md`.

## Mobile app info, rename and completion alignment (2026-12-06)

- The mobile app header replaces Online and the three-dot menu with an Info action. Its dialog reads the app name and version from `nsh.json`, shows author/Gmail, and provides two visual-only website and donation buttons.
- Device renaming now edits a draft and commits only after Save; failed persistence keeps the current name and leaves the dialog open.
- Completed-transfer Done actions are right-aligned on the approved transfer UI and mobile completion screen.
- Windows checks passed: formatting, `cargo check --workspace --offline`, `cargo test --workspace --offline` (78 passed, 1 ignored), and strict all-targets Clippy. No Android build/emulator or visual runtime check was performed in this pass.

## Receive, Send and Network settings implementation (2026-12-06)

- Settings schema v2 carries Receive, Send and Network controls with safe defaults, English/Vietnamese strings, favorite UUID+certificate-fingerprint records, separate PIN verifier storage, and a platform-aware receive destination. Temporary network enable/stop state is not serialized. Failed setting writes leave the prior committed value active; Language and local device name now also commit only after `Storage::set_item` succeeds.
- Quick Save goes through normal request validation and the same accept/session/upload pipeline. Quick Save for Favorites requires the exact saved UUID and certificate fingerprint; changed/zero fingerprints and missing PIN proof cannot auto-accept. PIN uses salted PBKDF2-HMAC-SHA256 (600,000 iterations) and a request/peer-bound HMAC challenge, with expiry, replay checks and peer/global lockouts. Startup repairs stale Require PIN state and fails closed if repair cannot persist.
- Windows directory and Android SAF document-tree destinations are validated. The chosen destination is revalidated and snapshotted when a request is accepted; already accepted sessions keep their destination. Android SAF code stages into app cache, streams into a new provider document and removes it if finalization fails. Fixed the owner-reported Android source errors: preserve picker cancellation as `None` and explicitly type the SAF child-name query result. Folder URI grant revocation and Android build/runtime remain unverified; no Android build was run under `AGENTS.md`.
- Auto Finish and Send/Receive History preferences are captured per accepted session. History stores bounded per-file terminal records locally. Network Start/Stop/Restart share the existing serialized controller; Stop is runtime-only, withdraws discovery/listener services and cancels active request sessions. A failed service exposes Restart.
- Desktop Send dialog now stays open after the request endpoint acknowledges receipt and remains visible while waiting for the recipient; acceptance moves to Transfers, and cancel closes the flow. The receiver expiry watcher now checks pending status locally instead of calling a TLS-authenticated status API without the sender fingerprint, which had dismissed each incoming dialog on its first poll. TLS-backed UI regressions verify both sender and receiver dialogs remain visible while pending.
- Windows checks passed: `cargo fmt --all -- --check`, `cargo check --workspace --offline`, `cargo test --workspace --offline` (78 passed, 0 failed, 1 ignored), and `cargo clippy --workspace --all-targets --offline -- -D warnings`. Maintained Rust sources are at or below 600 lines; `nsh build --release` and Windows packaging also passed. Launching the packaged executable produced a responsive Dosend window, but the captured content stayed uniformly gray with no visible UI, so Windows runtime flows are not visually verified. Android was not built or launched per `AGENTS.md`; SAF runtime remains owner verification.
- Known limits: folder selection transfers files and relative folder structure only; empty directories are omitted, and Android SAF build/runtime remain owner verification. Advanced scheduling, pause/resume, cancellation controls and transfer benchmarks in `file-transfer-engine.md` remain outstanding.

## Transfer UI refinements, persisted history and device names (2026-12-06)

- Transfers uses NSH buttons sized to their labels; completing the real transfer and pressing Done clears the finished session and returns to Home.
- History now reads real terminal snapshots from local application storage, with bounded per-file records, direction, peer, size, result and local timestamp. Search/filter use those records, and Clear History removes them from storage.
- Incoming request dialogs no longer show the extra approval/unpaired-sender descriptions. Cancel actions use a red background with white text on desktop and mobile.
- The mobile send-selection header now has only an inset Back action, shows Selected Items with aggregate size, and keeps Send/Cancel in a right-aligned row.
- First-run device names use the platform name plus an eight-character random UUID suffix and persist locally. The existing Settings rename action continues to update the local name.
- Windows verification passed: `cargo fmt --all -- --check`, `cargo check --workspace --offline`, and `cargo clippy --workspace --all-targets --offline -- -D warnings`. No Windows runtime capture was taken in this pass. No Android emulator/device or other non-Windows target was checked; those remain owner verification.

## Android receive finalization and Transfers refinements (2026-12-06)

- Android receive finalization now avoids hard links, which app-scoped Android storage does not reliably support. It reserves a collision-free name with exclusive creation and atomically renames the verified temporary file into place. Failed publication removes the partial file.
- Transfers content, including the accepted transfer view, is centered at a maximum width of 700 logical px. Transfer byte totals and speed have more top spacing and stay on one line on mobile. Desktop navigation icons now react to tab selection so the active icon turns black; the mobile tabs already used that behavior.
- Windows checks passed: `cargo fmt --all -- --check`, `cargo check --workspace`, and `cargo clippy --workspace -- -D warnings`. Android build/runtime and Windows visual behavior were not checked in this pass; Android verification remains with the owner.

## UI refinement, responsive pages and official app icon (2026-12-06)

- Transfers now shows only a centered localized idle label when no session is active. History, Devices and Settings share a centered 700 logical px maximum-width container.
- Devices actions are grouped on the right with a 21 px refresh icon and accessible tooltips. Accepted transfer footer actions are right-aligned, fit-content pills with localized Pause/Resume/Stop labels and lime/pink colors; they remain disabled until real control commands are supported.
- Replaced the in-app icon asset with a byte-identical copy of `specs/images/logo.png`; `nsh.json` already selected that production asset. The new cached SVG rocket has a black silhouette and transparent porthole and is shared across desktop/mobile.
- Windows verification: `cargo fmt --all -- --check`, `cargo check --workspace`, `cargo test --workspace` (70 passed, 1 ignored), `cargo clippy --workspace --all-targets -- -D warnings`, `nsh build --release`, and `nsh package --target windows --out .nsh/out-ui-refinement` passed. NSH generated the Windows runner, ZIP, installer and an eight-size ICO (16, 20, 24, 32, 40, 48, 64 and 256 px). The production logo hash matches the supplied source.
- No Android build, emulator or device was used. Android runtime and launcher-resource verification remain with the owner. Windows visual verification is also pending: the Windows capture returned a non-target window, so no further UI input was sent and no screenshot was saved.

## Real file streaming and Windows-to-Android routing (2026-12-05)

- Added the real accepted-session data plane: TLS 1.3, raw binary uploads, session-token and recipient validation, bounded 256 KiB streaming, BLAKE3 integrity verification, temporary destination files, collision-safe publication, throttled progress and a four-worker file pool.
- Receiving devices reject upload attempts until the user explicitly accepts. Windows saves received files in `Downloads\Dosend`; Android source code uses the selected SAF Content URI and app-scoped Dosend receive folder.
- Windows loopback TLS integration sends six real binary files after acceptance and verifies every finalized file. A registry test checks that an upload is rejected before acceptance. Android runtime and emulator interoperability were not checked.
- Windows checks: `cargo fmt --all -- --check`, `cargo check --workspace --offline`, `cargo test --workspace --offline` (70 passed, 1 ignored), and strict all-targets Clippy passed. The launcher PowerShell syntax and maintained Rust source line limits also passed.
- Windows reports an Android Emulator offline because mDNS advertises a guest-only NAT endpoint that the host cannot connect to directly. The existing debug launcher adds a UUID-scoped loopback route and ADB emulator-console redirection, then the normal pinned TLS probe establishes online status. It uses a dynamically selected host port; no firewall exception is added.
- Run `scripts/dev-windows-emulator.ps1 -PeerId '<Android-Dosend-UUID>'` in PowerShell with the emulator already running and Android Dosend foreground. Keep that session open. The owner verifies Android behavior under the current AGENTS.md.
- Fixed the Android-only receive-root cfg/module path and JNI Context borrowing reported in the owner’s Android build log. This follow-up does not run an Android build; Android compilation/runtime remain owner-verified under the current platform rule.
- Still outstanding against the full transfer-engine specification: folders, adaptive scheduling, segmented large files, connection reuse, cancellation, pause/resume, retries, benchmarks and non-Windows runtime validation.

## Accepted transfer UI baseline (2026-12-05; superseded by data-plane follow-up above)

- Rebuilt the accepted transfer screen for desktop and mobile around a role-colored progress card, 14 segmented blocks, a scrollable per-file list and fixed Pause/Stop controls. The rocket is now a custom inline SVG: it keeps the diagonal silhouette, round porthole, fins and star trail while using a clean black geometric style with a role-colored porthole.
- Bound the presentation to real accepted session metadata and domain progress. Preparing/Queued state shows the true byte totals, 0% and unavailable speed; no timer or fixture invents progress. Pause, Resume and Stop stay disabled because the transfer engine has no data plane or control commands yet.
- Runtime check: the updated Android x86_64 APK sent a real 20-byte text request to the updated Windows runner; Windows displayed and accepted it. Both apps opened the accepted transfer UI in Preparing at 0 B / 20 B. Pause/Stop appear muted and disabled. Captures: [Windows receiver](ui/screenshots/transfers/windows-preparing-receiver.png), [Android sender](ui/screenshots/transfers/android-preparing-sender.png). No firewall exception was added.
- `cargo fmt --all -- --check`, `cargo test --workspace` (66 passed, 1 ignored) and `cargo clippy --workspace --all-targets -- -D warnings` passed. Windows package and Android x86_64 package both built; Android APK installed and launched on API 37 emulator.
- Android verification is limited to this emulator and this request/approval flow; actual file bytes are not transferred. macOS, Linux, iOS and physical Android remain unverified.

## UI refinements and automatic discovery (2026-12-05)
- Enabled switches now use electric blue; desktop window minimum width is 700 px; active tab icons are black and inactive icons white. Replaced the Settings gear with a sliders icon and aligned Language/select on one row with the select at the right.
- mDNS browsing now refreshes automatically every 15 seconds while discovery is active. Existing TLS-verified peer probes keep liveness fresh every 20 seconds; missing discovery/server services retry automatically without requiring a manual scan.
- `cargo fmt --all -- --check`, `cargo check --workspace`, `cargo test --workspace` (66 passed, 1 ignored), and strict all-targets Clippy passed. Windows package built successfully.
- Windows visual recheck was stopped after the UI tool detected direct user input; runtime UI changes remain unverified in this follow-up. No Android emulator/device was launched, per platform verification rules.

## Whole-app Colorful Bento UI redesign (2026-12-05)
- Replaced the shared UI palette and refreshed desktop/mobile screens, navigation, cards, forms, progress states and dialogs with the black canvas and lime, pink, lavender, orange and blue surfaces. Existing navigation and transfer behavior remain wired to the same state and actions; the promotional artwork remains an image asset.
- `cargo fmt --all -- --check`, `cargo check --workspace`, `cargo test --workspace` (66 passed, 1 ignored), and `cargo clippy --workspace --all-targets -- -D warnings` passed. Windows and Android x86_64 packages built successfully.
- Visually reviewed the Windows runner at 1202 × 801 (Home, Devices, Settings and language dropdown). Built, installed and launched `.nsh/out-bento-android/Dosend.apk` on Android Emulator API 37; reviewed Home, Send Files, Text & Clipboard and Settings.
- This runtime review checked layout/navigation only; no file was selected and no transfer or peer interoperability was exercised. The Windows package built, and the NSH runner supplied the inspected window.

## Accepted transfer UI (2026-12-04)

- Implemented shared desktop/mobile transfer presentation against trasn.png: sender/receiver cards, generated transparent device/direction artwork, accessible NSH progress bars, grouped virtual file rows and role-dependent/terminal footer. No intermediate statistics panel.
- Bound actual accepted request metadata and per-file/domain snapshots with stable IDs, byte-weighted counters, validation and explicit completion. Back preserves the session; active engine states cannot be overwritten by a new request/draft. Unsupported engine commands remain disabled.
- Windows suite: 66 passed, 1 opt-in peer test ignored; strict Clippy, formatting and 600-line limits pass. A 100-file regression checks concurrent progress, screen identity and Done. Native fixture and real Windows/Android Emulator request acceptance were inspected.
- Android x86_64 APK built/installed/launched. SAF file → Windows acceptance and Windows text metadata → Android acceptance opened the correct send/receive screens. Real file streaming is still absent as permitted by the UI request's engine-capability exception.
- [Implementation, verification scope and screenshots](ui/transfer-screen.md); [asset prompts and paths](ui/transfer-assets.md).

## Connected rounded desktop tab treatment (2026-12-03)

- Removed the selected tab's underline and focus border. The selected 48 px tab uses the exact app background, a 28 px rounded cap and 16 px concave shoulders that meet the page. The surrounding rail uses the topbar surface.
- Reused NSH Tabs/Tab and native rounded views; no Canvas, raster assets or dependencies. Decorative shoulders ignore pointer/accessibility input. Hover and keyboard focus change label color without recoloring the selected background.
- Native Windows checks cover the first, middle and last tab, the connected background, removal of borders/underline and keyboard focus/arrow navigation. Windows all-targets tests pass 60 tests with 1 device test ignored; strict Clippy and formatting pass. Final captures and checks are recorded in [Home](ui/home.md). Non-Windows runtime remains owner verification.


## Windows receive follow-up and horizontal desktop tabs (2026-12-03)

- Reproduced and fixed receiver acceptance being blocked by a prior outgoing Accepted summary. Incoming and outgoing dialogs now have distinct identities, live incoming requests take priority, and orphan selections cannot create a Close-only outgoing panel.
- Removed the desktop Home hero and the sidebar. Replaced navigation with NSH horizontal tabs directly under the retained custom topbar. The advertisement badge and Learn more now hug content.
- Windows all-targets tests: 60 passed, 1 device test ignored; strict Clippy, formatting and source line limits pass. A native two-window real-TLS test verified forward acceptance followed by reverse acceptance without closing the old summary, plus Home/banner/navigation behavior.
- No Android device/emulator verification or protocol schema change. See [current verification](testing/desktop-receive-tabs.md) and [desktop Home](ui/home.md).


## Reciprocal discovery and receiver decisions (2026-12-03)

- A successful verified peer probe now sends a bounded reciprocal endpoint introduction. The receiving discovery controller independently verifies the introduced UUID/certificate and reachable LAN route before showing Online, allowing recovery when only one direction receives multicast.
- Recipient rows now select only. Send immediately becomes disabled Waiting; Cancel on the receiver restores the sender's original button/draft, while Accept opens the actual approved send/receive screen on both peers through token-scoped TLS status responses. The NSH dialog footer is horizontal on desktop and mobile.
- Request schema v2 adds a separate response token and real pending/accepted/rejected/cancelled status. Expiry, stale results, cancellation races, replay and changed certificates are covered. Both apps must be updated; the previous Android APK does not implement this protocol.
- Windows automated checks pass 57 tests (1 device test ignored). Actual native two-window Windows verification checked selection, disabled waiting, horizontal receiver actions, rejection/retry and accepted navigation over real loopback TLS. The final native viewport check keeps Close visible, and exact evidence is in [receiver-decision verification](testing/request-decisions.md).
- Android runtime and the reciprocal emulator discovery result remain for owner verification under the latest AGENTS.md. Accepted UI does not fabricate file-content transfer/progress; byte streaming remains unimplemented.


## Windows → Android Emulator routing (2026-12-03)

- Identified the emulator NAT route asymmetry reported by the owner. Added debug-only UUID-scoped loopback routes, preserving the existing TLS pin, UUID and protocol checks and real registry availability.
- Fixed repeated mDNS observations discarding a verified secondary endpoint. Added an explicit Windows development launcher that creates its own emulator console redirection, scopes environment changes to the process and cleans up its route when the session ends.
- Windows all-targets tests pass: 50 passed, 1 opt-in device test ignored. New real TLS tests cover verified route → registry → metadata POST/ACK, rejection of wrong identity/certificate, configuration limits and repeated/changed endpoint handling. The endpoint regression failed before the fix.
- Windows debug build, strict Clippy/all-targets, formatting, source line limits and launcher PowerShell syntax validation passed.
- Per the latest AGENTS.md, Android was not launched, inspected or built in this follow-up. The owner's Android frontend check of the new launcher remains outstanding. See [workflow and limitations](platform/windows-emulator-development.md) and [test evidence](testing/transfer-requests.md).

## Android selected files and real metadata requests (2026-12-03)

- Fixed the mobile virtual viewport constraint: short lists are normal columns; long lists have their own explicit 240 px VirtualList viewport. Rows are 48 px with one-line names, fixed icons/size and full-width Add more.
- Added a narrow Android SAF/ContentResolver Rust adapter using NSH's retained activity-result bridge. Opaque URI sources, real display names/available sizes and read grants stay in the shared draft without whole-file cache copies. Unknown provider/folder sizes remain unknown.
- Extended the existing pinned TLS discovery endpoint with a typed, bounded metadata request/ACK protocol, IDs, validation, duplicate suppression, rate limits, socket deadlines and expiry. Incoming sender identity remains unpaired/unverified; no file bytes or clipboard contents are serialized.
- Recipient rows and Send/Retry share an explicit guarded command. ACKs lead to a waiting notice, never simulated progress/history or acceptance. Removed the App-root simulation timer and sample Receive acceptance screens; global incoming notices offer Dismiss on every page.
- Added optional NSH native notification permission/show/press/close integration. Android declares POST_NOTIFICATIONS; denial/unavailability leaves in-app delivery intact.
- Fixed accepted Windows socket mode before synchronous TLS I/O. Verified manual peers remain usable when multicast is degraded. Corrected the preview example after Device UUID/Clone changes.
- Automated verification passes 46 Windows tests (plus an opt-in real-device test run separately), Windows build/strict Clippy, Android library check/strict Clippy and formatting. All maintained Rust files meet the 600-line limit.
- The owner opened the tool allowlist and explicitly authorized Android emulator verification. The current x86_64 APK was packaged/installed and real SAF selection, append/cancel/removal/scrolling, folder/media filtering and native notifications were checked. A recycled-row error found at runtime was fixed in both mobile and desktop bindings. Android→Windows app requests and Windows→Android requests through a local emulator forwarding/test peer received real ACKs. Direct mutual LAN reachability and a Windows frontend send to the emulator remain unverified. Actual screenshots and exact limits are linked in current verification.

See [current verification](testing/transfer-requests.md) and [wire protocol](protocol.md). Earlier entries below describe prior stages and are superseded where their simulation/verification notes conflict.

## Home screen redesign (2026-12-03)

- Implemented the combined desktop/mobile Home reference in `specs/images/home.png`, while retaining the existing NSH shell, real discovery state, navigation, send flow and receive preview. Transfer previews were removed from Home only.
- Split Home into desktop, mobile, nearby-device, and promotion modules. Added bundled hero and promotion artwork, matching color tokens, and an informational Pro preview dialog with no purchase action.
- Windows package and runtime verification passed. The screenshot is `specs/ui/screenshots/home/desktop-home-en.jpg`; Learn more and Dismiss were checked. The nearby list showed zero devices, and the Windows firewall prompt was canceled, so this run does not verify discovery.
- `cargo test --offline --lib` passed 32 tests. The final Android x86_64 APK packaged successfully; Android runtime was not launched or claimed, per the user's instruction and platform verification rules.

See `specs/ui/home.md` and `specs/ui/verification.md` for implementation details and evidence.

## Implemented

- Preserved the existing Dosend Home, navigation, theme, and native Rust/NSH 0.7.2 shell.
- Added the shared SendDraft model, content-selection flow, text composer, selected-item management, recipient selection, real file metadata, folder-size scanning, and duplicate detection.
- Added NSH native file/folder/media picker requests and Windows native file-drop handling on Home content and the Send Files flow.
- Replaced production nearby-device fixtures with a shared mDNS/DNS-SD discovery service, persisted UUID/TLS identity, bounded identity probing, device registry, manual local-IP probe, visibility/name controls, localized live lists and Android local-network permission/lifecycle handling. Simulated transfer service remains unchanged.
- Added a shared Send Files category action: Files, Folders and Photos & Videos open their native picker directly; Text & Clipboard opens the text composer. A successful selection moves to the Selected Files and devices UI without a Continue step.
- Enqueue metadata batches before leaving the picker screen. The dispatcher captures App's owner outside its effect and starts scans and watchdogs under that owner: clearing the command queue no longer cancels both tasks when the effect reruns. Virtualized size labels read current state; a stalled batch gets a terminal error after 30 seconds.
- Removed the checkmark and selected/pressed background from content-type cards; force NSH's Windows appearance to Dark so native window-control glyphs render white.
- Added Windows modal and Android/iOS full-screen Send Files flows, an explicit incoming preview, and simulated progress/queue UI. Mobile Back routing returns to the active flow.
- Set the product development target to macOS, Windows, Linux, Android and iOS. This discovery request explicitly authorized an Android API 37 x86_64 emulator build/runtime check in addition to Windows verification.
- Redesigned only the desktop confirmation step with compact file rows, aligned size/count summary, full-width Add more, official RadioGroup/Radio device rows and a fixed compact gradient Send footer. Added a shared reactive discovery snapshot and consistent submission validation. Mobile styling is retained.
- Kept one desktop modal host across selection steps and picker returns with no entrance animation. Guarded picker-time close requests and repeated flow opening to preserve an active draft. Only an overflowing selected-file list scrolls; the body and device section remain fixed.
- Added an isolated Windows confirmation preview example with locale/scenario shortcuts for owner verification.
- Added feature, architecture, UI, and test documentation under `specs/`.

## Verification

`cargo fmt --all`, Windows `cargo check`, and `cargo test --lib` passed (32 tests). The Android x86_64 package built, linked and launched on the API 37 emulator; the Windows runner built and launched. Runtime discovery was not mutual: Windows once listed an Android emulator advertisement as Offline, later both apps showed zero nearby devices, and Android never listed Windows. The emulator's NAT endpoint was not reachable from Windows. This does not verify physical-device interoperability. Android multicast-lock acquisition/release was observed across foreground/background transitions. Default `cargo test` fails while compiling `examples/send_confirmation_preview`: `examples/support/send_confirmation.rs:107` assigns an integer where `Device.id` is now a UUID; that adjacent example was left untouched. Picker/dialog regressions verify retained modal identity, guarded cancellation while the OS picker is open, repeated append/cancel/duplicate selection, preserved recipient/item IDs and scroll-view creation only for overflowing file lists. Metadata ownership regression tests still pass; confirmation tests cover bilingual labels, preserved payload text, stable device selection, disconnected/loading/error invalidation and immediate busy-state recovery after removal. The remaining visual and test limitations for the adjacent send-file work are in `specs/testing/send-files.md`, `specs/ui/verification.md` and `specs/ui/screenshots/send-confirmation/README.md`.

macOS, Linux and iOS runtime checks, and physical Android discovery, remain unverified.

## Remaining limitations

- Device discovery is implemented with mDNS/DNS-SD, but peer interoperability remains partially verified; see `specs/testing/device-discovery.md`. Transfer acceptance, speed, network transmission, authentication, incoming requests, destination selection, transfer persistence, and background transfer remain mocked or unimplemented.
- Native picker providers, permission recovery, lifecycle restoration and UI behavior on macOS, Linux, Android and iOS must be verified by the user.
- Device-card-targeted drop is not implemented; Home and Send Files content accept drops.
