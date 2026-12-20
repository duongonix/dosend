# Windows receive correction and desktop tabs — 2026-12-03

## Receive fix

The owner reported Windows→Android acceptance succeeds, but a subsequent Android→Windows request automatically shows only Close on Windows.

A regression reproduced a concrete stale-state error: after an outgoing request reached Accepted, the old ApprovedTransfer summary and Accepted RequestState disabled receiver Accept and caused the response dispatcher to ignore it. Those values describe a prior proposal, not running file-byte I/O.

AppState::can_accept_request now distinguishes a previous accepted summary from an outgoing Sending/Waiting request or a Transferring/Paused session. The latter remain guarded. Explicit receiver acceptance replaces the displayed summary and clears the old outgoing attempt/state, preserving local selected files. The old receiver decision remains immutable in its inbox.

Incoming and outgoing notices now have separate NSH dialog identities. A live incoming request always takes priority over an outgoing error notice. An orphan/expired selection cannot fall through to an outgoing Idle/Accepted panel containing only Close. Escape/Cancel in a receiver dialog is tied to that request ID.

New regression cases cover:
- Send → real peer accepts → receive the next Android-labelled request → Accept, without closing the previous accepted screen.
- Incoming request replaces an outgoing error dialog.
- Orphan notice does not render an outgoing Close-only dialog and does not hide the next live request.

The first regression failed before the fix and passes afterward. No request wire schema, UUID checks, response-token checks or TLS pinning was changed.

## Desktop refinement

The 44 px custom topbar is retained. The sidebar is removed. A 56 px horizontal nsh_base::Tabs/Tab list sits directly below the topbar with Home, Transfers, History, Devices and Settings; it owns tab roles, selection, focus and arrow-key movement. The content uses the full width below those two fixed rows. The accepted screen's height bound accounts for both rows.

Desktop Home starts with the three action cards. The headline, description and hero illustration are removed. The advertisement copy column aligns children to the start so its badge and Learn more measure to content/padding. The full promotional card remains full width. Mobile navigation/home composition is unchanged.

## Windows checks and evidence

- cargo test --offline --target x86_64-pc-windows-msvc --all-targets: 60 passed, 1 opt-in device test ignored.
- Windows debug app/example builds, strict Clippy/all-targets (-D warnings), formatting and maintained-source 600-line checks passed.
- Native verification uses examples/request_handshake.rs with two ephemeral, real loopback TLS servers and two independent application states. F7 in the second window prepares owned reverse-request text; Send and Accept are still real UI actions through the production protocol.
- The forward 1-item/23 B request was accepted. Without closing the first sender's accepted screen, a reverse 1-item/21 B request arrived with enabled Cancel/Accept; clicking Accept opened Receive files in the first window and Send files in the second.
- The reverse fixture labels its metadata platform Android. Both native windows and TLS servers ran on Windows; this is not an Android runtime claim.
- Native Home showed no hero/sidebar, a horizontal tab list, a content-width badge and Learn more button. Learn more opened its disclosure dialog. Mouse navigation and Tab→Right keyboard navigation reached the expected pages.
- Only the two owned verification windows were closed after checking. No Android emulator/device was launched or inspected.

Captures:
- [New desktop Home](../ui/screenshots/windows-desktop-tabs-home-v3.jpg)
- [Reverse incoming dialog above an old accepted summary](../ui/screenshots/windows-reverse-incoming-v3.jpg)
- [Windows receiver accepted the new request](../ui/screenshots/windows-reverse-accepted-v3.jpg)
- [Reverse sender received the accepted decision](../ui/screenshots/windows-reverse-sender-ack-v3.jpg)

The protocol remains v2 and requires no new Android protocol update relative to the preceding task. The owner verifies the actual Android-origin request after restarting the updated Windows build. Accepted UI still does not imply file-content transfer; the byte-streaming limitation is unchanged.
