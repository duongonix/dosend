# Dosend Web Phase 2

## Status

The browser app now registers a browser identity with the existing Cloudflare Worker, manages friends and presence, receives signaling through a short-lived WebSocket ticket, and transfers files directly between compatible Dosend Web browsers over WebRTC DataChannels.

The web implementation uses protocol version 3 and is isolated from native protocol version 2. A native WebRTC peer/channel adapter has now been added. It reuses the registered native certificate, validates SDP fingerprints, and negotiates the DataChannel label and protocol used by Dosend Web. It is not yet connected to Worker version 3 signaling, native request approval, or the existing native transfer engine. Native devices therefore continue using the existing ICE-nominated QUIC or TCP/TLS paths and do not advertise the WebRTC capability.

No production endpoint was called and no service was deployed during this implementation. Worker changes are additive and preserve the version 2 native signaling path.

## Capability matrix

| Capability | Browser implementation | Status |
| --- | --- | --- |
| Product website | Existing landing page remains at `/` | Implemented |
| App interface | SvelteKit app routes under `/app/` | Implemented |
| Browser identity | Non-extractable P-256 signing key, persistent device UUID, WebRTC certificate, fingerprint, and public Device ID | Implemented |
| Registration | Challenge-response registration and signed REST requests against the existing Worker | Implemented |
| WebSocket authentication | Short-lived, single-use Worker ticket in the WebSocket URL; the long-lived session token stays out of the URL | Implemented |
| Presence | Heartbeat and stop, browser platform label, WebRTC transport capability, and bounded STUN-reflexive candidate list | Implemented |
| Friend system | Send, accept, decline, cancel, remove, block, list and refresh requests/friends | Implemented |
| LAN discovery and QR pairing | mDNS, UDP, Bluetooth, Wi-Fi Direct, camera pairing and native socket access | Unsupported in browsers |
| WebRTC signaling | Version 3 offer/answer messages; Worker checks SDP type, DataChannel media section, size, and registered certificate fingerprint | Implemented |
| Browser-to-browser transfers | Approval, file manifest, bounded binary chunks, receiver backpressure acknowledgements, cancellation, progress and terminal history | Implemented; requires both peers online and compatible |
| Integrity | Incremental BLAKE3 hash at each peer and receiver verification before publishing each file | Implemented |
| Receive destination | User-selected directory through `showDirectoryPicker`; unsupported browsers cannot accept a transfer, and picker failures get a specific notice | Requires browser support and user approval |
| Native WebRTC peer adapter | Version 3 SDP negotiation, registered certificate binding, and Dosend Web DataChannel label/protocol | Implemented and loopback-tested |
| Native transfer interoperability | Worker version 3 routing, native request approval, and bridge into native file transfer/storage | Integration pending; capability not advertised |
| Text, PIN, pause/resume and notifications | Cross-device text flow, native PIN semantics, resumable transfer, and transfer notifications | Not implemented |
| PWA shell | Manifest, install prompt and static shell cache | Implemented; offline behavior not manually verified |

## Identity, signaling and friends

- The browser identity is created with Web Crypto and a WebRTC certificate. Its P-256 private signing key is non-extractable. The certificate fingerprint is registered with the same device record and checked against SDP fingerprints before accepting a peer connection.
- A browser signs Worker REST requests and uses the existing opaque session token only in the HTTPS Authorization header.
- Public Device IDs use the Worker-issued 4-4 Crockford format. The Add Friend field canonicalizes case, Unicode dash variants and whitespace, then leaves identifier validity and lookup to the Worker. A missing or self Device ID receives a specific target-unavailable notice instead of the generic signaling error.
- The inbox endpoint previously required custom WebSocket headers unavailable to the browser. The Worker now issues a short-lived, single-use ticket after signed REST authentication. The ticket is stored as a hash, consumed on WebSocket upgrade and never persisted as the browser session credential.
- Worker CORS and WebSocket Origin checks use the exact allowlist in `DOSEND_WEB_ORIGINS`. The default remains the configured Dosend web origin. Local development must explicitly set localhost origins.
- Browser presence advertises only `webrtc-datachannel-v1`. The Worker accepts version 3 transfer signaling only when the recipient advertises that transport. Version 2 ICE signaling for native clients remains unchanged.
- A browser client refreshes friends and pending friend requests after registration and relevant inbox events. It republishes presence and refreshes friend state every 25 seconds while online. Favorites remain local browser preferences.
- Network startup failures release any acquired single-tab lease and leave the online action available for retry.

## WebRTC transfer protocol

- The sender creates an offer using the registered WebRTC certificate, waits for ICE gathering, then sends the signed version 3 request through the Worker. The receiver checks the advertised friend identity and certificate fingerprint before creating an answer.
- Worker SDP validation bounds each description to 20,000 bytes, requires a WebRTC DataChannel media section and matching SHA-256 fingerprint, and enforces offer/answer setup roles.
- The DataChannel protocol is `dosend-web-v1` with the label `dosend-transfer-v1`. The manifest is sent in bounded JSON records. Binary messages contain a file ID, sequence number and at most 12 KiB of file data.
- The receiver acknowledges every eight chunks. The sender waits for acknowledgements, keeping in-flight data bounded. Sender and receiver hash incrementally with BLAKE3. A file is closed only after declared size and digest match.
- The receiver must select a directory before approving the request. The app detects `showDirectoryPicker` specifically and disables acceptance when unavailable. Picker and expired-request failures receive distinct notices. The browser writes files directly through File System Access rather than buffering whole files in memory. Relative paths are validated, existing files get a unique name, and incomplete open files are aborted on cancellation or failure.
- The app supports up to 100 files per request. It does not support text payloads, PIN challenges, pause/resume, or native transfer history interoperability.
- WebRTC uses STUN-only connectivity. No TURN service is configured. Some NAT and firewall combinations may prevent a direct connection. The browser can also refuse file-system access or terminate a backgrounded page.

## Native compatibility and scope

- The new standalone `src/services/discovery/webrtc.rs` module provides native WebRTC offer/answer negotiation and a bounded DataChannel handle. It imports the existing registered certificate and checks that its DTLS fingerprint matches the device identity.
- The existing native Cloudflare client, version 2 request DTOs, ICE agent, Quinn QUIC transport, TLS transport, PIN flow, native storage and UI remain on their existing paths. The new adapter is not called by those flows.
- The Worker routes version 2 and version 3 signaling separately. It defaults old stored sessions to version 2 and only emits SDP fields for version 3 sessions.
- Native presence does not advertise `webrtc-datachannel-v1`, so version 3 requests are not routed to native clients. Browser UI filters out online friends without that capability.
- Before native devices may advertise `webrtc-datachannel-v1`, the adapter still needs Worker v3 request/decision dispatch, native receiver approval, the browser DataChannel file protocol bridge into native safe storage, cancellation and transfer history integration, and regression tests for QUIC/TCP fallback.

## Data handling

- Browser preferences use versioned `localStorage` keys. Identity signing keys and the WebRTC certificate are stored in IndexedDB using structured cloning.
- Transfer history stores metadata only and is bounded to 1,000 records. File bytes are streamed peer-to-peer and are not uploaded to the Worker or saved in IndexedDB.
- Selected file references remain in the current tab until cleared or closed. The receiver must explicitly choose where files are written.
- The service worker caches the static application shell only. It excludes signaling, authentication, and file-transfer data.

## Architecture and dependencies

- `src/lib/app/core/identity/browser-identity.ts` creates, validates and persists the browser identity.
- `src/lib/app/core/signaling/cloudflare-client.ts` signs Worker requests, publishes presence, and manages friends and transfer signaling.
- `src/lib/app/core/signaling/inbox-connection.ts` obtains a ticket and maintains the WebSocket inbox.
- `src/lib/app/core/signaling/webrtc-transfer.ts` owns the WebRTC offer/answer and browser transfer state machine.
- `src/lib/app/storage/identity-store.ts` and `history-store.ts` own browser persistence.
- `cloudflare/dosend-signaling/src/session-description.mjs` validates WebRTC descriptions. `transfer-api.mjs` keeps version 3 Worker request handling separate from the native version 2 route behavior.
- `@noble/hashes` provides the BLAKE3 implementation used in the browser. The native Rust application does not depend on it.

## Verification record

- Windows `npm run check` passed with zero errors and warnings.
- Windows `npm run build` passed and wrote static output to `dosend-web/build/`.
- Worker `node --check src/index.mjs` passed. Worker unit tests passed 29/29, including SDP fingerprint and setup-role validation, legacy version 2 ICE routing, and version 3 capability gating.
- Windows `cargo check --lib --offline` passed. The native adapter loopback test negotiated a WebRTC DataChannel with the registered device certificate and exchanged a text frame. `cargo test --lib --offline -- --test-threads=1` passed with 163 passed, 2 ignored, and no failures.
- Strict Clippy with `-D warnings` remains blocked by nine existing diagnostics in discovery, request and toast modules. No Clippy diagnostic points to the new WebRTC adapter.
- No browser-to-native or native-to-browser file transfer was run. Cross-browser, independent-network, Android, macOS, Linux and iOS runtime behavior is unverified.
- STUN discovery and WebRTC connection tests can contact the configured STUN service when an online browser starts a transfer. No such transfer was run during this implementation.
- No production API request or deployment was performed.

## Remaining work

1. Connect the native peer adapter to Worker version 3 signaling and the existing native request approval pipeline.
2. Bridge the `dosend-web-v1` DataChannel transfer messages into native streamed storage and transfer history.
3. Add two-browser integration tests for registration, friendship, acceptance/rejection, cancellation, invalid SDP, large files, empty files, path safety and BLAKE3 failure.
4. Verify connection behavior across independent networks and decide whether a TURN relay is an approved product requirement.
5. Advertise native WebRTC capability only after Windows file-transfer interop and owner verification on other supported platforms.
