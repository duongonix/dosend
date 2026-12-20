# Receiver decisions and reciprocal discovery — 2026-12-03

The [Windows receive and desktop-tab follow-up](desktop-receive-tabs.md) supersedes the old accepted-summary lock and 57-test count below. Current Windows suite: 60 passed, 1 ignored. The receiver can accept a later reverse request without first closing a prior accepted summary.

## Implemented behavior

A recipient row selects only. Send sets SendingRequest before the app-owned worker posts metadata; the selected-file footer immediately becomes disabled Waiting. A received ACK leads to WaitingForRecipient with status polling through the same pinned TLS endpoint. The selected files/device are locked while waiting and no outgoing waiting modal covers the flow.

The receiver uses NSH 0.7.2 nsh_base::dialog. Its footer has 48 px Cancel and Accept controls in one horizontal flex row, on both desktop and mobile compositions. Cancel/Escape records Rejected. The sender reads that decision, keeps its draft/recipient and restores Send. Another explicit send uses a new ID/token. Accept records an immutable Accepted decision and opens the approved send/receive screen on the receiver, then on the sender after polling. No simulated transfer or completion is started.

Sender close/cancellation, cancelled-dialog removal, expiry, wrong decision token, stale worker results and certificate changes are handled. Accepted requests cannot later be changed to Rejected/Cancelled. Request schema is now version 2 with a separate unguessable response token; both applications must be rebuilt.

After a successful discovery TLS probe, a bounded public-endpoint introduction is sent back to that peer. The recipient verifies the introduced UUID/certificate and reachable LAN endpoint with the existing probe pool before adding it Online. This works when multicast is missing in one direction and reverse unicast connectivity exists. It does not assume that an mDNS advertisement is authenticated or implement arbitrary NAT traversal. See [protocol](../protocol.md).

## Windows verification

Windows all-targets tests: 57 passed, 1 opt-in device test ignored. The new tests use real loopback rustls/HTTP for Pending, Accept, Reject, duplicate, cancellation, expiry, wrong token/certificate, legacy protocol rejection and reverse identity introduction. Invalid/self/public/loopback/oversized introductions are rejected. NSH Core tests run both desktop and mobile compositions to check separate selection/send actions, receiver footer bounds and horizontal arrangement, draft preservation and accepted navigation.

Final Windows strict Clippy/all-targets (-D warnings), debug desktop build and cargo fmt --all -- --check passed. All maintained source files are within 600 physical lines. The final all-targets suite passed 57 tests with 1 opt-in device test ignored. Only the two owned verification windows were closed; the owner's existing desktop/emulator sessions were left in place.

Native verification uses the explicit Windows debug example examples/request_handshake.rs. It creates an ephemeral real rustls peer, two independent AppStates and two native windows, using only owned verification text. Neither normal application startup nor a release build starts this fixture. The existing test-support server is reused, and its sockets/worker are released on example cleanup.

Observed through actual Windows UI:
- Selecting the recipient enables Send without sending a notice.
- Pressing Send makes the existing footer Waiting and disabled; no waiting modal appears.
- The receiver's NSH dialog has Cancel/Accept horizontally.
- Cancel restores the sender's Send button and preserves the selected item.
- A second Send produces another real notice. Accept opens Receive files on the receiver and Send files on the sender with matching 1-item/23-byte metadata.
- Native inspection found the sender's Close button below the desktop viewport. The accepted screen now receives the bounded desktop content area directly instead of being nested in the page's outer Scroll; an explicit height bound follows the current window and shell header. The final native capture shows Close entirely visible; only the file list scrolls.

## Evidence

- [Disabled sender waiting](../ui/screenshots/windows-request-waiting-v2.jpg)
- [Receiver horizontal footer](../ui/screenshots/windows-incoming-actions-v2.jpg)
- [Sender restored after rejection](../ui/screenshots/windows-request-rejected-v2.jpg)
- [Receiver accepted screen](../ui/screenshots/windows-receiver-accepted-v2.jpg)
- [Final sender accepted screen with visible footer](../ui/screenshots/windows-sender-accepted-v2.jpg)

windows-sender-accepted-before-layout-fix-v2.jpg records the pre-fix clipped footer and is not a passing layout capture.

## Scope and owner steps

The newest AGENTS.md restricts agent verification to Windows. No Android emulator/device was launched, inspected or built for this follow-up. NSH Core mobile composition tests run on Windows and are not Android runtime evidence. The owner confirmed Windows now sees Android Online using the prior explicit emulator development route; the reverse discovery fix still needs owner runtime verification.

Rebuild/install Android from the updated source (the previous APK lacks request schema v2 and peer introduction), then reopen both applications and run the existing Windows emulator launcher. Keep Android Dosend foreground and visible. The mutual introduction is repeated after verification/re-probing; both the UUID and certificate must match.

At the time of this verification, the approved screen reflected a real receiver decision but actual file-content streaming and destination storage were not implemented. The 2026-12-05 data-plane follow-up adds Windows-verified real streaming; see [current transfer-engine status](../networking/file-transfer-engine.md#current-implementation-status-2026-12-05). Pairing and Android runtime transfer verification remain outstanding.
