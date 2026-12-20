# Metadata send-request and receiver-decision protocol v2

## Scope and transport

Dosend extends its existing discovery HTTPS listener with `POST /v1/transfer-requests`. The sender uses the verified registry UUID, socket endpoint and SHA-256 certificate pin. The same TLS 1.3 server serves `GET /v1/device/info`; capabilities include `transfer-request-v2`, `peer-introduction-v1`, `mutual-tls-v1` and `pin-challenge-v1`. No second HTTP application server, cloud service, cleartext fallback or redirect was added. Quinn and Tokio are dependencies for the optional QUIC UDP data transport.

The control plane registers a proposal and a real receiver Accept/Reject/Cancel decision. Acceptance opens the shared send/receive screen on both peers and authorizes the v1 file data plane below. Discovery certificate pinning protects the selected recipient endpoint; it is **not by itself authenticated pairing**. Built-in control and upload clients present their persisted self-signed TLS client certificate; the server binds the observed certificate fingerprint to the request and checks it again for decisions and uploads. A presented certificate proves possession of its private key, but the sender's claimed UUID/name is trusted only when a favorite matches both UUID and certificate fingerprint. Manual requests remain explicitly reviewable; a changed favorite fingerprint blocks Quick Save.

## JSON schema

A request contains:

- `protocol_version: 2`, random UUID `request_id`, separate random UUID `response_token`, non-nil `sender_id`, `recipient_id`.
- `sender_name` (same 64 character/240 byte limit as the local identity), `sender_platform` (32 bytes).
- `items`: 1–256 file payload entries with stable nonzero unique `id: u64`, safe relative `name`, `kind`, optional `size_bytes: u64`, optional `mime_type`. A selected directory is expanded on the sender into its non-empty file entries; no directory node is sent as a payload.
- `item_count`, checked `total_size` (null if any size is unknown), `expires_at_unix_ms`.

Kinds are file, image, video, audio, document, archive, text or unknown. Folder selection is represented as file entries whose slash-separated relative names preserve the directory tree. Relative names are at most 384 UTF-8 bytes; each segment follows the existing safe-name rules and excludes control characters, absolute paths, traversal, Windows reserved names, and unsafe terminal dots/spaces. Partial folder size is represented as unknown, never as an exact total. Empty directories are omitted because only file payloads are represented. MIME values are at most 127 ASCII bytes with a type/subtype. Unknown fields and malformed JSON/UUIDs are rejected. Known sizes are checked for overflow even if another size is unknown.

The DTO has no source/path/URI/permission/text-content field. Android grants and storage locations stay local. Request expiry is 60 seconds; receivers reject expired timestamps and timestamps more than 65 seconds ahead (5 second clock allowance). Receiver retention is capped at 60 seconds from receipt. Devices with significantly different clocks may reject a request.

Success is HTTP 200 with `{ "protocol_version": 2, "request_id": "...", "status": "received" | "duplicate" }`. ACK means the metadata was registered, never that the recipient accepted it.

Errors are JSON `{ "error": "..." }`: invalid_request (400), unsupported_version (426), recipient_mismatch/policy_rejected (403), busy (429), expired (410). The current hidden-device policy closes connections rather than issuing an ACK. Client errors also distinguish timeout, unreachable endpoint, changed certificate and invalid response.

## Limits, replay and lifetime

HTTP headers are capped at 2 KiB and request bodies at 192 KiB. Framing requires one Content-Length for POST/responses, rejects transfer encoding, redirects, duplicate lengths and truncated bodies. The ACK body is capped at 4 KiB. A fixed local listener pool allows four active connections. A socket deadline applies throughout handshake/read/write: sender connect limit 3 seconds, whole operation 8 seconds; receiver operation 8 seconds. Accepted Windows sockets are explicitly returned to blocking mode before synchronous rustls I/O.

The inbox is bounded: event channel 8, recent registry/UI queue 128, source rate table 64. A socket IP can submit eight validated requests in ten seconds, including duplicate attempts. A matching ID and identical metadata produces duplicate ACK without another UI/system notice. Reusing an ID with changed metadata is rejected. Entries expire; registry capacity produces busy rather than unbounded allocation.

Sender state: Idle → SendingRequest → WaitingForRecipient on ACK, then Accepted, Idle on rejection, Failed or Expired. A device row only selects; an explicit Send/Retry starts I/O. Before the POST starts, the send button is disabled and says Waiting. A waiting modal no longer covers the selected-file dialog. Pending decisions are polled every 750 ms through the exact pinned receiver endpoint; no reverse callback connectivity is required. Temporary connection failures keep the original wait/TTL and cannot authorize another request. Rejection retains the selected files/device and restores Send; a new attempt has a new ID/token. Closing the sender flow requests remote cancellation, also after an in-flight initial POST settles. Stale results cannot change a newer attempt. Failed retries of unchanged metadata may reuse the ID/token within TTL.

POST /v1/transfer-requests/status and /cancel accept at most a 1024-byte DecisionQuery: protocol_version, request_id and response_token. Responses contain only protocol_version, request_id and decision (pending, accepted, rejected or cancelled). The query must match both the receiver UUID and the stored token. Only a local receiver UI action can accept/reject. Terminal decisions cannot be changed; replay of the initial POST still returns Duplicate and never emits another notice. Cancel only changes Pending. Expired requests cannot be accepted. Tokens are transmitted only inside pinned TLS, never placed in URLs or shown in UI.

Both peers must be updated for request schema v2; older APKs do not implement decisions or peer introduction. Discovery protocol_major remains 1; the HTTPS API collection paths retain their /v1 namespace.

## Reciprocal discovery introduction

After a real peer passes a TLS UUID/pin probe, the discovery worker may POST its own public identity and bounded LAN listener endpoints to /v1/discovery/introduce using that peer's exact pinned endpoint. The receiver queues at most eight validated candidates and the existing four-worker probe pool verifies the reverse endpoint's UUID/pin before it becomes Online. No fixture device, forced availability, public endpoint, local loopback introduction or certificate bypass is used. Manual/dev routes remain separate. Hidden or background-suspended discovery does not consume introductions; the server respects network visibility.

Introduction JSON is capped at 2048 bytes, requires a non-self/non-nil UUID, supported discovery major, nonzero fingerprint/port, valid labels and at most eight literal private/link-local endpoints. The existing local-address validator is reused. Registry keys merge introduction and mDNS observations. A successful direction can therefore restore discovery in the other direction when multicast is unavailable, provided the advertised reverse endpoint is actually reachable. Re-probes periodically repeat the introduction. The same four-worker concurrency slots are retained until both the probe and its optional introduction finish; network deadlines still bound each operation. This does not solve arbitrary NAT traversal.

## PIN challenge and file data plane

When Require PIN is enabled, a request without a proof receives HTTP 428 with a 60-second challenge containing random salt and nonce, challenge ID, request ID, sender/recipient UUIDs and the PBKDF2 work factor. The sender derives the verifier from the six-digit PIN using PBKDF2-HMAC-SHA256 (600,000 iterations), then sends an HMAC-SHA256 proof bound to all challenge/session identities and nonce inside pinned TLS. The PIN itself is never sent. A challenge is replay-idempotent for the exact proof, expires, and is invalidated when PIN configuration changes. PIN data is stored separately from ordinary settings as a salted verifier. Five wrong attempts per certificate fingerprint within five minutes trigger a 60-second peer lock; the bounded global limiter also locks after 25 failures. Challenges and attempt tables have fixed bounds.

After acceptance, each file is sent with `PUT /v1/transfer/{request_id}/files/{file_id}`. The authorization token is in the TLS-protected Authorization header. `Content-Length` covers the declared file bytes plus a trailing 32-byte BLAKE3 digest; file bytes are raw binary, never Base64 or embedded in JSON. The current per-file limit is 1 TiB. Sender and receiver stream through reusable bounded buffers; a shared adaptive controller caps workers at 16 on desktop and 8 on mobile. The receiver verifies byte count and digest in a temporary file before publishing and returning HTTP 201 with a versioned `UploadAck`. Request ID, file ID, response token, recipient UUID and the request's observed client-certificate fingerprint are checked before data is accepted. Failure reporting uses `POST /v1/transfer/failure`.

### Negotiated throughput and recovery extensions

`GET /v1/transfer/capabilities` advertises `connection-reuse-v1`, `batch-transfer-v1` and `segmented-transfer-v1`. Each feature is used only when the receiver advertises it. Keep-alive is bound to explicit HTTP/1.1 request and response headers; workers reuse a bounded TLS connection across files.

The separate `GET /v1/transport/capabilities` response is served inside the same mutually authenticated TLS 1.3 session and contains a negotiation version, device UUID, actual TCP listener port, optional bound QUIC port, and supported secure transport kinds. The sender checks UUID and TCP-port equality against its pinned device endpoint before selection. A 404 means a legacy peer and retains the existing TCP/TLS route. The service advertises QUIC only after its UDP listener binds successfully. The saved transfer preference is `automatic` (QUIC when mutually supported with TCP fallback), `tcp-tls`, or `quic` (required, with no fallback).

For QUIC, each bidirectional stream carries the existing bounded HTTP/1.1 transfer framing into the same receiver handler and authorization/session code. ALPN is `dosend-quic/1`; the sender pins the recipient's certificate and presents its local identity certificate. 0-RTT is disabled. Single-file uploads, small-file batches, and parallel segment uploads use this adapter; segment status/checkpoints remain transport-independent. Windows loopback tests verify a 128 MiB segmented payload by final BLAKE3 hash. This verifies data integrity and routing on one host, not comparative throughput or physical-network interoperability.

Batch upload uses `PUT /v1/transfer/{request_id}/batch`, a `DSB1` binary frame with up to 128 entries and a combined payload limit of 16 MiB. Each entry carries a file ID, byte length, raw bytes and BLAKE3 digest. Batches contain files no larger than 256 KiB; larger files use individual uploads.

Files at least 128 MiB may use parallel 16 MiB segments via `PUT /v1/transfer/{request_id}/files/{file_id}/segments/{index}`. Each segment declares its offset, length, whole-file size and BLAKE3 file hash, then appends a segment digest. The receiver checks ranges, writes to a deterministic `.part` file, syncs data, and persists a `.meta` checkpoint with verified segment bits and hashes. On restore, each marked range is re-hashed before it is considered complete. `POST /v1/transfer/session/segments/status` returns the validated bitmap; the sender compares the manifest/hash before skipping completed segments.

`POST /v1/transfer/session/status` is authoritative for completed files after retries or process restart. Network retries are limited to five with jittered 0.5–8 second backoff; the sender queries session status and omits receiver-confirmed completed files. Local sender attempt metadata and receiver accepted-session records are encrypted/authenticated with AES-256-GCM before storage in NSH `Storage`. This recovery supports interrupted sessions; active-transfer pause/resume controls and user-initiated cancellation are not implemented.

Receive destination is validated when the request arrives, revalidated and snapshotted when it is accepted. Filesystem destinations create each validated relative directory segment without following symlinks and use non-overwriting collision names. Android document-tree destinations stage bytes in app cache and publish through SAF `DocumentsContract`, recreating nested directories; provider errors roll back the created document. Folder picking expands to at most 256 files and 1024 visited directories; symbolic links and special files are rejected. Empty directories are not preserved. Windows source checks are the agent verification target; Android SAF build/runtime remain owner verification.

## Client-side route selection and recovery

Route selection does not change the wire protocol or protocol version. The sender's device record may contain up to eight exact local-network endpoints verified against the same UUID and pinned TLS fingerprint. It tries the lowest measured identity-probe latency first and may try another verified endpoint on timeout/unreachable errors. Certificate/identity, protocol, policy, and data-integrity errors fail closed and never trigger route failover.

A recovered transfer keeps its original `request_id` and `response_token`. After reconnecting over a verified endpoint, the sender re-queries `/v1/transfer/session/status` and the existing segment-status endpoint before resuming. The receiver remains authoritative for completed files and durable segment checkpoints. Retries remain capped at five with the existing jittered backoff. `ConnectionLost` is a local terminal UI/domain error, not a new remote JSON or HTTP response.

## App events and notifications

The HTTPS handler validates and registers a request, then publishes a typed flume event. The app-root listener updates NSH Signals on the engine thread. Global notices are independent of Home, Transfers, History, Devices, Settings and the sender draft. Incoming notices use nsh_base::dialog with actual metadata, bounded filename preview, count/size, and a fixed horizontal footer with Cancel and Accept on desktop and mobile. Escape/Back has rejection semantics. Expiry or authenticated sender cancellation removes the pending dialog. Acceptance opens the real approved-request screen on the receiver immediately and on the sender after its next status response.

Native notifications use NSH 0.7.2's permission/show/press/close APIs. Android declares POST_NOTIFICATIONS; NSH's backend owns the Android 13 permission prompt and notification channel. A denial/unavailable platform never blocks in-app notice delivery. System notice IDs equal request IDs, and a press selects the live request; native Windows/Android activation is handled by NSH. Dismissal and expiry close its system notice. No foreground service or reception by a terminated app is implemented.

See [verification](testing/transfer-requests.md) and [Android selected files](ui/send-files-android.md).
