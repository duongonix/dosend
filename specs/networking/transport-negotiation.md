# Dosend — Transport Negotiation

## Status — 2026-12-07

Windows source, automated tests, and loopback integration cover TCP/TLS and QUIC negotiation. The initial QUIC endpoint and transfer adapter are implemented. Wi-Fi Direct and BLE are not implemented; this document does not claim physical-device interoperability or product performance.

## Capability exchange

After the sender opens the existing pinned TLS 1.3 transfer connection, it requests:

```text
GET /v1/transfer/capabilities HTTP/1.1
GET /v1/transport/capabilities HTTP/1.1
```

The second request is made only when the first response supports keep-alive and `connection-reuse-v1`. The bounded transport response contains a version, device UUID, actual TCP port, optional QUIC UDP port, and supported transport kinds. It is served inside the authenticated transfer TLS connection. The sender validates the UUID, the TCP port against the selected endpoint, and the QUIC-port/transport consistency before using the result.

HTTP 404 on the new route identifies a legacy peer. Automatic mode keeps the existing TCP/TLS path. Existing `/v1/transfer/capabilities` behavior remains intact. A verified loopback development route may alias the peer's advertised TCP port; that route still verifies peer UUID and TLS fingerprint but skips only the route-port equality check and uses TCP/TLS because the Windows emulator redirection forwards TCP only.

## Selection and settings

The persisted `transfer_preference` setting has three values:

- `automatic` (default): choose QUIC when both peers advertise it, then fall back to TCP/TLS on ordinary QUIC availability/connectivity errors. If an established QUIC data stream later fails transiently, the retry path checks receiver-authoritative session state and retries over TCP/TLS.
- `tcp-tls`: always use TLS over TCP.
- `quic`: require QUIC and surface a localized transport-unavailable error when it is not mutually available or cannot connect.

Certificate-pin errors and ALPN/protocol errors fail closed in every mode; they do not trigger a TCP downgrade. The Settings screen exposes these choices in English and Vietnamese. The capability exchange itself remains TLS-authenticated even when file payloads use QUIC.

## QUIC transport

The server binds UDP 53318 when available, otherwise an ephemeral UDP port, on the active local TCP interface addresses. It advertises the actual port only after all listener endpoints start. Failure to start QUIC leaves the existing TCP service available. The TLS 1.3 ALPN is `dosend-quic/1`; clients pin the remote certificate fingerprint and present their local Dosend certificate. No 0-RTT application data is sent.

Each QUIC bidirectional stream carries the existing bounded HTTP/1.1 transfer framing. The server dispatches the stream into the same authenticated request handler as TCP/TLS, so transfer authorization, PIN policy, manifests, storage checks, progress, BLAKE3 verification, batching, segment checkpoints, and session recovery are shared. Parallel segmented uploads open independent bounded streams on a pooled peer connection. No second transfer engine or plaintext path was added.

## Resource bounds

- Client connection pool: at most 32 peer connections.
- Server connections: 20 desktop / 8 mobile.
- Active server streams: 16 desktop / 8 mobile.
- QUIC concurrent bidirectional streams: 16 desktop / 8 mobile; unidirectional streams are disabled.
- Receive windows: 8 MiB per stream and 32 MiB per connection.
- Idle timeout: 30 seconds.
- Connection handshake timeout: 4 seconds; stream-open timeout: 8 seconds.

The existing transfer buffer pool and adaptive concurrency remain authoritative for file reads and writes. The QUIC adapter uses blocking `Read`/`Write` at the existing worker boundary and performs async Quinn I/O on the bounded Tokio runtime; the UI thread does not perform transfer I/O.

## Compatibility and recovery

- Legacy peers without the transport route continue using TCP/TLS in automatic mode.
- Peers without a working QUIC listener omit QUIC and use TCP/TLS.
- If a QUIC connection or an established QUIC data stream fails in automatic mode, the client opens a pinned TLS/TCP connection. For transfer retries, it first queries the receiver's accepted session and completed segments before resuming over TCP/TLS. Forced QUIC does not downgrade.
- Segment retries query the existing authenticated session state and reuse verified segment checkpoints regardless of the stream adapter. A Windows loopback integration test sends a 128 MiB segmented file through QUIC and verifies the received BLAKE3 hash while allowing only the two TCP control connections.
- The implementation does not use QUIC 0-RTT. No separate application-level connection racing or custom connection migration policy is configured.

## Connection candidate selection

Discovery routes and file transports are separate choices. The registry groups up to eight exact endpoints under one device UUID only after each endpoint passes the advertised UUID and TLS fingerprint check, records the measured probe latency, and uses the lowest-latency verified route first. A “Local network” tag means at least one such usable route exists; it does not distinguish Wi-Fi from Ethernet. This build has no Wi-Fi Direct or BLE candidate provider.

The request client retries the same pinned request over the next verified endpoint only for timeout or unreachable errors. It does not fail over on certificate, identity, protocol, policy or payload validation errors. For an interrupted file transfer, the sender reconnects through a remaining candidate and queries the same receiver session ID and response token before reusing receiver-confirmed files or segment checkpoints. After a retryable QUIC data-plane error in automatic mode, the retry path forces TCP/TLS before resuming.

## Verification and limitations

Windows checks passed `cargo fmt --all -- --check`, `cargo check --workspace --offline`, `cargo test --workspace --offline` (116 passed, 1 ignored), strict all-target Clippy, and the 600-line source scan. The QUIC integration test exercises real loopback UDP/TLS, certificate pinning, negotiation, segment streams, server authorization, and final file hashing. There are no physical LAN, Android, Wi-Fi Direct, BLE, packet-loss, memory-profile, CPU, battery, or comparative throughput measurements. The loopback test proves correctness for this host, not that QUIC is faster or interoperable on every OS. The Windows app's accessibility tree was readable, but its capture rendered uniformly gray and the UI automation helper could not reactivate it; the connection tag's visual rendering remains unverified.

macOS, Linux, Android, and iOS were not built or run in this pass, in accordance with `AGENTS.md`. Wi-Fi Direct and BLE still require platform API implementations and physical hardware validation. Connection-type diagnostics, connection racing, negotiated live transport display, and benchmark suites remain future work.
