# Internet P2P architecture and implementation status

## Current backend

Dosend's Internet control plane is Cloudflare-only: Workers handle HTTPS and authenticated WebSocket upgrades, D1 is authoritative for registered device identities and friendship state, and the SQLite-backed `SignalingState` Durable Object handles hibernatable inbox connections, presence, replay protection, rate limits, and short-lived transfer negotiation state. Firebase is deprecated and is not used by the Rust application runtime.

Each installation preserves its existing Dosend UID, P-256 device key, and TLS certificate fingerprint. The Worker verifies short-lived signed challenges, allocates one unique Crockford Device ID, and issues opaque sessions whose hashes are stored in D1. Signed requests bind method, path, timestamp, nonce, and body digest. New registrations are independent; no root device or bootstrap token is required. First-use proof establishes possession of the proposed key, not historical ownership of an arbitrary UID.

D1 stores device identity, sessions, friendships, pending friend requests, blocks, and durable event metadata. Durable Objects provide realtime presence, WebSocket inbox delivery, replay/rate counters, and bounded signaling sessions. File contents, PINs, private keys, local absolute paths, and transfer progress are never sent to Cloudflare. The Local P2P send path remains independent of Cloudflare availability.

## Implemented

- Cloudflare Worker `dosend-signaling` at `https://dosend-signaling.duongonixx.workers.dev`, D1 `dosend-state`, and SQLite Durable Object binding `STATE`.
- P-256 challenge-response registration, seven-day opaque session tokens, signed REST requests, nonce replay rejection, and immutable existing key/fingerprint bindings.
- Unique persistent Crockford public Device IDs; D1 device/friend state; friend request acceptance/rejection/removal/blocking; offline friend records.
- Authenticated WebSocket inbox using Durable Object Hibernation, serialized connection attachments, bounded event retention, acknowledgements, and alarm cleanup.
- Network Server lifecycle integration: registration can run independently of Local P2P; starting the server publishes presence and opens the inbox socket; stopping it withdraws presence, aborts the inbox task, and ignores stale events.
- The active Rust tree no longer contains the old RTDB REST client, Firebase SSE decoder, or Firebase Auth integration tests. Its WebSocket payload model is `InboxEvent`; a legacy local-store key remains only to preserve already allocated public Device IDs.
- Presence lease with a 20-second heartbeat and 60-second expiry; it signals online availability but does not imply direct connectivity.
- Authorized transfer-request, accept/reject/cancel, expiry, and bounded candidate signaling. Cloudflare never receives file bytes or PINs.
- The existing local QUIC/TLS transfer engine and BLAKE3 verification remain the only file-transfer path; no separate cloud file engine or relay is introduced.

## Data migration

The completed one-time import placed three validated device records and two reciprocal friendship rows in D1. Firebase UIDs, tokens, presence, inboxes, challenges, sessions, and private credentials were not imported. The D1 ledger records `firebase-cutover-v1`. This repository no longer contains Firebase client code, import tooling, Worker helper code, project configuration, or local database-rule copies. No remote Firebase records, deployed rules, or credentials were modified by this local cleanup.

## Verification

- Worker unit tests: 20/20 pass, including the per-IP rate-sharding regression test. Wrangler dry-run passed for deployed Worker version `bd598539-1f1b-405a-a440-8b29f53737f8`.
- Live Cloudflare integration: 15 checks passed for fresh registration, public ID uniqueness, invalid proof rejection, bearer/session UID authorization, replay rejection, WebSocket events, friendship, transfer metadata redaction, acceptance, candidate relay, expiry, and session revocation. Temporary UIDs were deleted; D1 returned to three devices, two friendship rows, zero blocks, and zero pending requests.
- Windows `cargo fmt --all -- --check` passed. Workspace tests passed: 156 library tests, 2 ignored, and the production-storage acceptance test. Sender-confirmation UI tests wait for the prior fixture transfer to become terminal because the fixture uses Android `content://provider/...` sources that are not readable on Windows; these tests verify the accepted screen/session, not successful file transfer.
- `cargo check --workspace` passed. Strict Clippy with `-D warnings` remains blocked by four unrelated UI style lints (two needless returns in `ui/dialogs/qr.rs`, two collapsible conditionals in `ui/toasts.rs`).
- Rebuilt `.nsh/out/windows/Dosend-setup.exe`. Direct launch created a process and native window handle, but the computer-use surface could not enumerate or capture it; UI rendering and app-to-Worker registration remain unverified.
- An existing test transfers a 2 MiB fixture over a loopback Quinn path and verifies BLAKE3. Loopback does not prove NAT traversal or Internet file transfer.

## ICE implementation and verification status

The application uses the maintained `rtc-ice` RFC 8445 agent over a shared UDP socket. It forms candidate pairs from local host and STUN server-reflexive candidates and the peer's signaled candidates, performs authenticated STUN connectivity checks, resolves controlling/controlled roles and conflicts in the ICE agent, nominates the selected pair, and keeps RFC 7675 consent fresh with authenticated Binding checks. Consent loss transitions through disconnected/failed states. ICE restarts generate new credentials, replace remote candidates, preserve the negotiated role, and run a fresh checklist. Candidate signaling and restart offer/answer events are participant-bound, rate-limited, replay-checked, bounded, and expire. Unconsumed in-memory remote offers expire after 90 seconds, with the local offer registry capped at 128 entries.

`IceUdpSocket` demultiplexes STUN and QUIC datagrams on one underlying UDP socket. Quinn is given that same socket, and Internet connections use the selected route's exact local endpoint and nominated remote address. A receiver's authenticated Cloudflare preview acceptance authorizes the signaled P2P transfer; the sender does not require a redundant direct TCP registration before using the nominated ICE/QUIC route. The existing QUIC TLS peer fingerprint, receiver approval/PIN path, Unified Transfer Engine, and BLAKE3 integrity checks remain in use. File contents never pass through Cloudflare.

Windows verification covers a loopback two-peer negotiation, selected local/remote route checks against the exact sockets, ICE credential restart and re-nomination, and a 2 MiB QUIC file transfer with BLAKE3 verification. Worker unit and live signaling tests cover restart offer/answer delivery and replay/participant rejection. Loopback is not proof that NAT mappings work across public networks.

A live Android-emulator-to-Windows attempt exposed two sender-side defects and added a focused regression check. First, Rust serialized transfer item metadata as `size_bytes`/`mime_type` while the Worker validates `sizeBytes`/`mimeType`; `SignalingItem` now serializes camelCase and a unit test covers the wire shape. Second, the sender previously awaited the direct request response before checking the Cloudflare acceptance event. The P2P path now performs that direct compatibility request in a background task and handles authenticated Cloudflare acceptance independently, so a slow direct request cannot block acceptance. Workspace compilation and the targeted serialization test pass. Live Worker request creation and decision delivery both returned `200`, and both ICE agents reached `Connected`; a fresh post-fix request was delivered to the Windows inbox, but the receiver still needs to accept it to verify Quinn/file completion. This emulator and Windows runner share the development environment and do not prove reachability across independently routed networks. STUN-only direct connectivity can still fail with symmetric/endpoint-dependent NATs or restrictive firewalls; TURN and relays are intentionally out of scope, so universal reachability is not promised.

## Direct request binding and nearby P2P

Cloudflare previews redact filenames and MIME types. When the authenticated QUIC request arrives, the receiver checks the pinned sender fingerprint, request and recipient IDs, expiry, item IDs, kinds and sizes, and total size before replacing the preview with validated file metadata. A second direct request cannot change the accepted metadata.

For a discovered nearby device with a valid pinned fingerprint, Send P2P can use the existing authenticated local request and QUIC data transport. A conflicting fingerprint in a friend record prevents selecting that local route. Internet routes still require an eligible candidate, active signaling and presence. PIN and receiver acceptance remain enforced.

QUIC LAN connections and ICE preparation select the registered UDP socket matching the OS route to the peer. Segmented transfers open additional streams on the LAN QUIC port for local peers and on the nominated ICE route for Internet peers. LAN P2P prefers QUIC and can fall back to the pinned TCP/TLS connection when QUIC is unavailable; certificate or protocol validation failures never trigger fallback. Internet P2P still requires nominated QUIC. Transfer failures surface the corresponding localized error in the sender notification.

## Locations

- Main app website: `https://dosend.duongonixx.workers.dev`.
- Signaling Worker: `https://dosend-signaling.duongonixx.workers.dev`.
- Worker implementation and operations: [cloudflare/dosend-signaling/README.md](../../cloudflare/dosend-signaling/README.md).
- The retired Firebase backend is documented in [the cleanup archive](firebase-setup.md). Local Firebase integration and rollback files were removed from the repository. Remote Firebase resources were not changed.
