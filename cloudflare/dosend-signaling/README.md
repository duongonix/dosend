# Dosend Cloudflare signaling backend

The application runtime uses Cloudflare only for Internet identity, friend state, presence, and transfer signaling. The website remains at `https://dosend.duongonixx.workers.dev`; the signaling API is `https://dosend-signaling.duongonixx.workers.dev`.

## Infrastructure

- Worker: `dosend-signaling`, deployed on Workers Free.
- Current deployed version: `e52d0750-c8ab-4727-b2d0-5cf8ff8cc72f`.
- D1: `dosend-state` (`DB` binding), APAC database ID `8de2a4f9-d1bb-49c1-b029-9cffb6107bc0`.
- SQLite Durable Object: `SignalingState` (`STATE` binding), addressed per device/session and per rate-limit key.
- Worker cron: every 15 minutes, for bounded D1 expiration cleanup.
- No Firebase Auth, RTDB, SSE, Google service account, KV, R2, TURN, file relay, or paid service is part of the current runtime.

## Authentication and authorization

Each installation registers its existing Dosend UUID, P-256 public key, and TLS certificate fingerprint. The Worker issues a 60-second challenge with a domain-separated signing string. The existing private key proves possession; Firebase Auth and bootstrap enrollment are not used. Existing migrated identities and public Device IDs are immutable. A new UID's first key claim proves possession of that key, not historical ownership of an arbitrary UUID.

Successful proof receives a seven-day opaque session token; D1 stores only its SHA-256 hash. Every REST request uses the bearer token plus a P-256 signature over method, path, timestamp, nonce, and body hash. Nonces are consumed in the per-device SQLite Durable Object. Public Device IDs are unique eight-character Crockford codes allocated with a D1 uniqueness constraint.

Friend requests are stored in D1 and create reciprocal friendship rows only on recipient acceptance. Blocking removes both relationship directions. Internet transfer requests require registered reciprocal friends, no block, and a live receiver presence lease. Receiver acceptance, existing PIN policy, and the Local P2P authorization pipeline remain in the app. File bytes, PINs, private keys, local paths, and transfer progress never enter Cloudflare.

## WebSocket and presence

The Worker authenticates inbox upgrades before routing them to the device's `SignalingState` object. The object uses `acceptWebSocket()` and serialized connection attachments for WebSocket Hibernation. Events are bounded, acknowledged over signed HTTPS, and expired by Durable Object alarms. The app maintains one authenticated WebSocket while the Network Server is running, publishes presence every 20 seconds, and stops the socket/presence on Stop or shutdown. Presence includes the signed device platform so online friends can display the appropriate device icon. Older clients without a platform remain compatible. Presence expires after 60 seconds.

## Browser WebRTC signaling

Dosend Web sends signed HTTPS requests with its registered P-256 identity. Because browser WebSocket APIs cannot set the native Authorization headers, the Worker issues a 32-byte, single-use inbox ticket that expires within 30 seconds. The ticket is passed only on the browser's WebSocket URL and is consumed before the connection is routed to the per-device Durable Object. Web requests require an exact allowed Origin. Configure `DOSEND_WEB_ORIGINS` as a comma-separated list of allowed website origins when deploying from a non-default origin.

Browser peers publish the version 3 `webrtc-datachannel-v1` capability and exchange validated SDP offers and answers through the existing authenticated, friend-authorized signaling routes. The Worker relays signaling metadata only. WebRTC DataChannel payloads stay peer-to-peer. The browser client currently offers transfers only to peers advertising this capability.

Native clients continue using the existing version 2 ICE signaling and QUIC or TCP/TLS transports. A native WebRTC peer adapter exists in the app, but it is not yet integrated with Worker version 3 request decisions or file-transfer storage, so Web-to-native and native-to-Web file transfer remain unavailable. Native presence does not advertise the version 3 capability. The additive Worker paths do not change native version 2 request handling. No Worker deployment was performed for this web implementation.

The Windows Worker test suite passes 29/29 tests, including version 2 native ICE compatibility and version 3 capability gating. The suite uses local fixtures and does not make production API calls.

Public request rate limits are sharded by Cloudflare-provided client IP, avoiding one global rate-limiter object. Device-specific challenge and signaling limits use device-scoped keys.

## Database and Firebase migration

`migrations/0001_cloudflare_only.sql` creates devices, opaque auth sessions, friendships, friend requests, blocks, and durable event storage. `0002_migration_ledger.sql` adds an idempotent import ledger and pending-request uniqueness. The one-time import is complete. Firebase-specific import tooling and the unused Worker helper have been removed from this repository.

The completed import contains three device records and two reciprocal friendship rows. No Firebase Auth UID, token, presence, request, inbox, or private credential was imported. The D1 ledger contains `firebase-cutover-v1`. This cleanup removed local Firebase files only. It did not modify the remote Firebase database, deployed rules, or credentials.

## Development and verification

From this directory:

```powershell
node --test tests/*.test.mjs
node tests/live-cloudflare.mjs
wrangler deploy --dry-run
wrangler deploy
```

The bounded live test creates isolated P-256 identities, tests registration, invalid proofs, session authorization/replay, WebSocket delivery, friendship, request decisions, candidate signaling, expiration, and session revocation. Afterward delete only the reported temporary test UIDs from D1 and verify the migrated application records remain. Never print tokens or private keys.

## Status and limits

The current Worker unit suite passes 29/29, including the added browser-origin, one-use WebSocket ticket, and version 2/version 3 capability checks. The last recorded Wrangler dry-run and deployment were for version `e52d0750-c8ab-4727-b2d0-5cf8ff8cc72f`; no deployment was performed for the browser or native WebRTC adapter work. The focused Windows loopback test verifies ICE restart, candidate re-nomination, exact Quinn socket routing, and a 2 MiB transfer with BLAKE3. No live cross-network file transfer has been verified; loopback does not exercise independent NATs.

The app uses `rtc-ice` for RFC 8445 checks, role handling and nomination, plus RFC 7675 consent freshness and ICE restart. STUN and QUIC share one UDP socket; Quinn uses the nominated local endpoint and remote candidate. TURN/relay fallback is intentionally absent, so some NAT/firewall combinations will fail. Internet P2P remains unverified until a transfer succeeds between genuinely separate public network paths.
