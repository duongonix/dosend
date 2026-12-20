# Dosend — High-Performance File Transfer Engine

## Implementation status (2026-12-07)

The implementation combines direct LAN discovery and an authenticated TLS 1.3 transfer data plane. Discovery reuses mDNS and adds bounded UDP fallback, literal private/link-local IPv4 and IPv6 candidates, and interface refresh. Imported QR cards do not authorize transfers. These are source-level capabilities; this agent verifies on Windows only.

Transfers use raw binary streams, BLAKE3 integrity checks, collision-safe temporary-file publication, bounded adaptive workers and a shared buffer pool (64 MiB desktop / 24 MiB mobile budget). Peers negotiate capabilities before using HTTP/1.1 keep-alive pooling, batches of at most 128 files / 16 MiB (each file at most 256 KiB), or 16 MiB segments for files at least 128 MiB. Segment checkpoints persist a verified bitmap and per-segment hashes beside the partial file; restore re-hashes committed ranges before trusting them. Sender recovery metadata and receiver accepted-session metadata are authenticated-encrypted in `transfer-sessions-v1.json` in the app-private data directory. NSH context and the identity-derived encryption key are captured on the engine thread; background workers never call NSH Storage. Record and index changes commit together using a synced temporary file and atomic rename, bounded to 128 records per direction and 16 MiB overall. Existing encrypted NSH records remain readable during migration. Retries are capped at five with jittered backoff and query receiver status to skip completed files.

Folder selection now expands into bounded file entries while preserving validated relative paths. The receiver recreates parent directories through filesystem or Android SAF adapters, rejects unsafe path components and symbolic links, and uses collision-safe publication. Folder enumeration is capped at 256 files and 1024 visited directories; special files and symlinks are rejected, and empty directories are omitted. Active-transfer pause/resume controls and user-initiated cancellation are not implemented. Resume is for interrupted or recovered sessions. A reproducible Windows loopback harness is documented in [transfer performance checks](../testing/transfer-performance.md); no pre-change baseline or real-LAN benchmark is available, so the sample results are not product performance claims. Windows tests do not verify Android, macOS, Linux or iOS runtime behavior; those remain owner verification under `AGENTS.md`. See [protocol](../protocol.md), [progress](../progress.md), and [device-discovery testing](../testing/device-discovery.md) for wire behavior and verification scope.

Phase 5 adds a TLS-authenticated transport-capability endpoint, persisted transport preference, and a bounded QUIC transport adapter. QUIC carries the existing transfer protocol and now supports both pooled file/batch requests and parallel segmented uploads through the shared authorization, checkpoint, and integrity code. Windows loopback verifies a 128 MiB file over QUIC; this is a correctness check, not a performance benchmark. BLE and Wi-Fi Direct are not implemented. An alternate authenticated endpoint failover test now covers interruption during a segmented TCP/TLS upload; QUIC-to-TCP interruption recovery still lacks a transport-switch fault-injection test. See [transport negotiation status](transport-negotiation.md) for protocol limits and verification scope.

For each authenticated device the sender selects from the bounded set of TLS-verified local-network endpoints, ordered by measured identity-probe latency. Automatic transport mode tries QUIC first when available and switches to pinned TCP/TLS after a retryable QUIC data-plane failure; an explicit QUIC preference remains strict. If a route becomes unreachable during a transfer, recovery is bounded by the existing five retry attempts. The sender reuses the same request ID and response token, checks the receiver's accepted session and segment bitmap, and continues only from receiver-confirmed state. A terminal connectivity failure is surfaced locally as `ConnectionLost`; it does not create a second receive session or claim unverified bytes. The Windows test switches between two loopback TCP ports sharing one receiver identity and checkpoint store; this proves endpoint recovery logic, not failover across physical Wi-Fi/Ethernet adapters.

## 1. Overview

The Dosend File Transfer Engine is a high-performance, cross-platform, peer-to-peer data transfer system implemented in Rust.

The engine is responsible for transferring files, directories, images, videos, documents and text directly between devices without requiring Internet access, cloud storage or centralized servers.

The primary design goals are:

- Maximum network throughput.
- Concurrent file transfers.
- Adaptive transfer concurrency.
- Minimal memory consumption.
- Low CPU overhead.
- Efficient disk I/O.
- Responsive application UI.
- Reliable and secure communication.
- Support for extremely large files.
- Cross-platform compatibility.
- Offline-first operation.

Performance is a fundamental architectural requirement, not an optional optimization.

The engine must be designed to utilize available network bandwidth efficiently while respecting the capabilities of the sender and receiver.

---

## 2. Supported Platforms

Supported design targets: Windows, macOS, Linux, Android and iOS. Shared Rust transfer logic is used with platform-specific source/destination storage adapters. Current agent runtime verification is Windows-only; the owner verifies other platforms.

The core transfer engine must remain platform-independent.

Platform-specific functionality must be isolated behind storage, networking and operating system abstractions.

Native Shell is responsible for application presentation and user interaction.

The transfer engine must not depend directly on Native Shell UI components.

---

## 3. Existing System Integration

The existing Dosend application already provides device discovery and device-to-device communication.

The transfer engine must integrate with the existing:

- Device Discovery Engine.
- Device Registry.
- Device Identity.
- Selected Item Model.
- SendDraft.
- Transfer Request Protocol.
- Incoming Transfer Notification.
- Application Event System.
- Application State.
- Localization System.

Do not create duplicate discovery services, device registries or networking stacks.

Inspect the existing implementation before extending the architecture.

Existing working functionality must remain operational.

---

## 4. Network Architecture

Dosend uses a direct peer-to-peer networking architecture.

Devices communicate directly using their reachable network endpoints.

No centralized relay server is required for local transfers.

Supported network environments:

- Local Wi-Fi networks.
- Ethernet networks.
- Mixed Wi-Fi and Ethernet networks.
- Android Wi-Fi hotspots.
- Windows mobile hotspots.
- USB tethering when IP connectivity is available.
- Wi-Fi Direct in future releases.

The transfer engine must operate without Internet access.

Internet availability must not be used as a prerequisite for local file transfers.

The only fundamental network requirement is bidirectional IP connectivity between the participating devices.

Network isolation, operating system firewalls and platform restrictions must be handled explicitly.

---

## 5. Transfer Technology

The initial transfer protocol uses HTTPS binary streaming over TCP/IP.

Technology stack:

| Layer | Technology |
|---|---|
| Architecture | Direct Peer-to-Peer |
| Network | IP |
| Transport | TCP |
| Application Protocol | HTTPS |
| Encryption | TLS 1.3 |
| Runtime | Native Shell async tasks with bounded blocking transfer workers |
| HTTP Server | Existing bounded HTTP/1.1 framing over rustls |
| HTTP Client | Existing pinned rustls stream client |
| Data Representation | Raw binary |
| Metadata | JSON |
| Integrity Verification | BLAKE3 |
| Buffer Management | Reusable bounded `Vec<u8>` buffer pool |
| Cancellation | Internal atomic stop checks; user-initiated active-transfer cancel is not wired |

The existing networking stack must be reused wherever suitable.

The transfer protocol must not depend on WebSocket communication for bulk file data.

WebSocket or another existing control channel may be used for lightweight control events.

Bulk file data must be transferred using efficient binary streaming.

Do not encode file contents using Base64.

Do not embed file contents inside JSON payloads.

---

## 6. Recommended Rust Dependencies

Evaluate and reuse suitable existing dependencies.

Recommended libraries:

| Library | Responsibility |
|---|---|
| tokio | Asynchronous runtime and I/O |
| axum | HTTP request handling |
| hyper | Low-level HTTP transport |
| reqwest | HTTP client and streaming requests |
| rustls | TLS implementation |
| tokio-rustls | Asynchronous TLS integration |
| rcgen | Device certificate generation, if required |
| bytes | Efficient byte buffer management |
| tokio-util | Stream adapters and cancellation |
| blake3 | High-performance content hashing |
| serde | Protocol serialization |
| serde_json | Metadata serialization |
| uuid | Unique identifiers |
| socket2 | Advanced socket configuration |
| tracing | Structured diagnostics |
| thiserror | Typed errors |
| jni | Android native integration, when required |

These dependencies are recommendations, not mandatory additions.

Prefer the existing project dependencies when equivalent functionality is already available.

Avoid unnecessary dependencies, duplicated runtimes and redundant abstraction layers.

---

## 7. Core Architecture

The transfer engine must be divided into independent subsystems.

```text
TransferEngine
├── SessionManager
├── TransferManager
├── TransferScheduler
├── AdaptiveConcurrencyController
├── ConnectionPool
├── TransferQueue
├── SenderPipeline
├── ReceiverPipeline
├── BufferPool
├── StorageProvider
├── IntegrityVerifier
├── ProgressTracker
├── ResumeManager
├── TransferEventBus
└── PerformanceMonitor
```

Each subsystem must have a clearly defined responsibility.

The engine must support asynchronous execution without blocking the UI thread.

All queues, buffers, workers and background tasks must have explicit resource limits.

---

## 8. Control Plane and Data Plane

Separate lightweight control operations from bulk file transfer operations.

### 8.1 Control Plane

Responsible for:

- Transfer requests.
- Request acknowledgements.
- Accept and decline responses.
- Session creation.
- Session authentication.
- File manifest exchange.
- Pause commands.
- Resume commands.
- Cancellation commands.
- Transfer status.
- Error reporting.
- Completion acknowledgements.

Control messages must remain small and responsive.

Bulk data transfers must not prevent control messages from being processed.

### 8.2 Data Plane

Responsible for:

- Opening source files.
- Reading binary data.
- Streaming file contents.
- Receiving binary data.
- Writing destination files.
- Chunk handling.
- Integrity verification.
- Transfer progress measurement.

The data plane must prioritize throughput.

Control messages must not be queued behind large file payloads.

---

## 9. Transfer Session Lifecycle

Every accepted transfer request creates a dedicated transfer session.

```text
Draft
  ↓
RequestSent
  ↓
AwaitingAcceptance
  ↓
Accepted
  ↓
Preparing
  ↓
Transferring
  ↓
Verifying
  ↓
Completed
```

Additional states:

```text
Declined
Paused
Interrupted
Resuming
Cancelled
Failed
Expired
```

A transfer request acknowledgement does not indicate user acceptance.

Actual file transmission must begin only after the receiving device explicitly accepts the request or an existing authorized auto-accept policy permits it.

Every session must have:

- Unique session ID.
- Sender device ID.
- Receiver device ID.
- Authorized file manifest.
- Session authentication token.
- Creation timestamp.
- Expiration policy.
- Transfer configuration.
- Cancellation state.
- Progress state.

Session tokens must be generated using a cryptographically secure random number generator.

Tokens must be scoped to the authorized session and recipient.

---

## 10. File Manifest

Before transferring data, the sender must prepare a manifest describing the selected items.

Conceptual structure:

```rust
pub struct TransferManifest {
    pub session_id: SessionId,
    pub items: Vec<TransferItem>,
    pub total_items: u64,
    pub total_known_bytes: u64,
}

pub struct TransferItem {
    pub id: ItemId,
    pub name: String,
    pub relative_path: Option<String>,
    pub kind: TransferItemKind,
    pub size_bytes: Option<u64>,
    pub mime_type: Option<String>,
}
```

Supported item types:

- File.
- Directory.
- Image.
- Video.
- Audio.
- Document.
- Archive.
- Text.

File categories may be represented as metadata rather than separate storage types.

Never transmit:

- Absolute source filesystem paths.
- Android Content URIs.
- Local storage credentials.
- Android URI permissions.
- Unrelated private information.

Directory enumeration must be asynchronous.

Do not load file contents while constructing the manifest.

Large directory manifests must support bounded or paginated processing.

The receiver must authorize the manifest before accepting file payloads.

---

## 11. Concurrent File Transfer

Concurrent file transfer is a mandatory feature.

Dosend must not transfer every selected file sequentially by default.

Multiple files must be transferred simultaneously using independent asynchronous transfer workers.

Example:

```text
Transfer Queue
├── File A — Worker 1
├── File B — Worker 2
├── File C — Worker 3
├── File D — Worker 4
├── File E — Queued
└── File F — Queued
```

When a worker completes its current file, it must immediately acquire the next eligible file from the queue.

The scheduler must avoid unnecessary idle time.

Do not create one operating system thread per file.

Use asynchronous tasks managed by the shared Tokio runtime.

The number of active workers must remain bounded.

---

## 12. Adaptive Concurrency

The transfer engine must implement adaptive concurrency.

A fixed worker count cannot provide optimal performance across every device and network environment.

The engine must dynamically adjust active transfer concurrency based on:

- Measured network throughput.
- Sender CPU utilization.
- Receiver processing capacity.
- Storage read throughput.
- Storage write throughput.
- Available buffer budget.
- Network latency.
- Connection failures.
- Receiver backpressure.
- Device thermal conditions when available.

### 12.1 Initial Configuration

Suggested initial configuration:

| Parameter | Desktop | Android |
|---|---:|---:|
| Initial file workers | 4 | 3 |
| Minimum file workers | 1 | 1 |
| Maximum file workers | 16 | 8 |
| Initial buffer size | 256 KiB | 256 KiB |
| Buffer pool budget | 64 MiB | 24 MiB |
| Maximum segments per large file | 8 | 4 |

These values are initial tuning parameters.

They are not verified performance benchmarks.

The final configuration must be validated using real runtime measurements.

The effective concurrency must respect both sender and receiver limits.

Global resource limits must apply across all active sessions.

### 12.2 Concurrency Adjustment

The controller should begin with the initial worker count.

Periodically evaluate aggregate throughput and resource utilization.

Increase concurrency when:

- Additional workers produce meaningful throughput improvements.
- CPU utilization remains acceptable.
- Storage is not saturated.
- Buffer usage remains within budget.
- Receiver capacity remains available.

Decrease concurrency when:

- Aggregate throughput stops improving.
- Throughput decreases significantly.
- Storage becomes saturated.
- Receiver backpressure increases.
- CPU utilization becomes excessive.
- Connection errors increase.
- Memory pressure becomes significant.

Use measurement windows, hysteresis and cooldown periods to prevent rapid oscillation.

Suggested evaluation interval:

1–3 seconds.

Suggested minimum throughput improvement threshold:

5–10%.

The controller must optimize aggregate throughput rather than individual file speed.

Reducing concurrency must not discard successfully transferred data.

---

## 13. Large File Parallel Transfer

Concurrent file transfer alone is insufficient when the user selects only one extremely large file.

Dosend must support segmented parallel transfer for suitable large files.

Example:

```text
Large file: 8 GiB

Segment 1: Offset 0 GiB — 2 GiB
Segment 2: Offset 2 GiB — 4 GiB
Segment 3: Offset 4 GiB — 6 GiB
Segment 4: Offset 6 GiB — 8 GiB
```

Each segment may be transferred through an independent data stream.

The receiver writes each segment to its authorized byte range.

Segment ranges must:

- Never overlap unintentionally.
- Never exceed the declared file size.
- Be validated before writing.
- Be tracked independently.
- Support retry and integrity verification.

The receiver must maintain an explicit segment completion map.

A file must not be marked complete until all required ranges have been received and verified.

### 13.1 Segmentation Policy

Suggested initial threshold:

128 MiB.

Files below the threshold should normally use a single stream.

Files above the threshold may use multiple streams when measurements indicate a performance benefit.

Segmentation must remain adaptive.

Multiple streams must not be forced when one stream already saturates the network.

### 13.2 Segment Scheduling

Use bounded, dynamically scheduled byte ranges.

Suggested logical segment size:

8–32 MiB.

The logical segment size is independent of the in-memory streaming buffer size.

A 32 MiB segment must not require a 32 MiB memory allocation.

Segments must be streamed using reusable small buffers.

### 13.3 Storage Requirements

Parallel segment transfer requires suitable random-access capabilities.

Before enabling segmentation, verify:

- The source supports seeking or independent ranged reads.
- The destination supports positioned writes.
- The storage provider supports safe concurrent access.
- Sufficient destination storage is available.

If these capabilities are unavailable, automatically fall back to sequential streaming.

Android Content URI providers must not be assumed to support seeking.

---

## 14. Transfer Scheduling

The scheduler must efficiently handle mixed workloads.

Example:

- One 20 GiB video.
- Ten 100 MiB archives.
- One thousand small images.

The scheduler should support:

- Large file segmentation.
- Concurrent independent file transfers.
- Small file prioritization.
- Fairness between active sessions.
- Dynamic worker assignment.
- Work stealing where beneficial.
- Bounded task queues.

Small files should complete quickly without indefinitely starving large files.

Large files should continue transferring while smaller files are processed.

The total number of file and segment workers must share a global concurrency budget.

Do not allow each file to independently create its maximum number of segment workers.

---

## 15. Small File Optimization

Transferring thousands of small files individually can introduce significant protocol and filesystem overhead.

The engine should support an optional small-file batching strategy.

Suggested small-file threshold:

64 KiB.

Suggested batch payload target:

1–4 MiB.

Multiple small files may be transmitted using a framed binary stream.

Each frame must contain sufficient metadata to identify:

- File ID.
- Payload length.
- Destination-relative path reference.
- Content verification information.

The receiver must reconstruct files independently.

Do not require the sender to create a temporary ZIP archive.

Do not require the receiver to extract a complete archive before accessing files.

Batch processing must preserve:

- Individual file identity.
- Directory structure.
- Individual file completion.
- Error reporting.
- Cancellation behavior.
- Integrity verification.

Enable batching only after protocol compatibility and performance have been validated.

---

## 16. Streaming Data Pipeline

The engine must use streaming I/O.

Never read an entire file into memory before transmitting it.

Required pipeline:

```text
Source Storage
    ↓
Asynchronous Reader
    ↓
Reusable Buffer
    ↓
Incremental Integrity Hash
    ↓
HTTPS Binary Stream
    ↓
Receiver Stream
    ↓
Incremental Integrity Hash
    ↓
Destination Writer
```

The pipeline must overlap reading, networking and writing where beneficial.

Do not introduce unnecessary intermediate copies.

Do not perform unnecessary serialization of binary file contents.

The engine must support files significantly larger than available system memory.

---

## 17. Buffer Management

Use bounded reusable buffers.

Suggested initial buffer size:

256 KiB.

Supported tuning candidates:

- 64 KiB.
- 128 KiB.
- 256 KiB.
- 512 KiB.
- 1 MiB.

Buffer sizes must be benchmarked across supported platforms.

Implement a shared buffer pool when profiling demonstrates allocation overhead.

The buffer pool must:

- Reuse allocated memory.
- Limit total retained memory.
- Support concurrent workers.
- Avoid excessive synchronization.
- Apply backpressure when exhausted.
- Release unnecessary retained memory under pressure.

Avoid repeated large Vec allocations inside hot transfer loops.

Use Bytes and BytesMut where appropriate.

Do not claim end-to-end zero-copy transfer when TLS, hashing or platform storage APIs require copying.

Minimize avoidable copies instead.

---

## 18. Backpressure

Backpressure is mandatory.

The sender must not continuously read data faster than the receiver can consume it.

If network or storage throughput decreases, the upstream pipeline must slow down automatically.

Requirements:

- Bounded channels.
- Bounded buffer pools.
- Bounded in-flight data.
- Bounded task queues.
- Receiver-advertised capacity.
- Cancellation-aware waits.

Do not use unbounded channels for bulk file payloads.

Do not allow slow receivers to cause unlimited memory growth on the sender.

The engine must propagate backpressure throughout the complete storage-to-network pipeline.

---

## 19. Connection Management

Avoid establishing a new TCP and TLS connection for every file.

Use persistent connections and connection pooling.

Requirements:

- HTTP keep-alive.
- Connection reuse.
- Bounded connections per peer.
- Configurable idle connection timeout.
- Connection health monitoring.
- Automatic reconnection where appropriate.

Support HTTP/1.1 and HTTP/2 when compatible with the existing stack.

HTTP/2 multiplexing may reduce connection overhead for concurrent requests.

However, multiple TCP connections may perform better for some workloads.

The transport layer must allow benchmarking both approaches.

Do not assume HTTP/2 is always faster.

Do not repeatedly perform TLS handshakes for every small file.

---

## 20. TCP Optimization

Use operating system TCP autotuning by default.

Potential optimization areas:

- Socket send buffers.
- Socket receive buffers.
- TCP_NODELAY for latency-sensitive control traffic.
- Connection reuse.
- Appropriate keep-alive configuration.
- Reduced connection establishment overhead.

Do not apply arbitrary socket buffer values globally.

Do not disable congestion control.

Do not modify system-wide networking settings.

Apply socket-level tuning only when measurements demonstrate a benefit.

The engine must remain compatible with normal Windows and Android networking behavior.

---

## 21. Storage Abstraction

Define platform-independent storage interfaces.

Conceptual capabilities:

```rust
pub struct StorageCapabilities {
    pub sequential_read: bool,
    pub random_access_read: bool,
    pub sequential_write: bool,
    pub positioned_write: bool,
    pub persistent_access: bool,
}
```

Storage providers must expose capabilities required by the scheduler.

Conceptual providers:

```text
StorageProvider
├── WindowsStorageProvider
├── AndroidStorageProvider
├── LinuxStorageProvider
└── MemoryStorageProvider
```

The memory provider may be used for text payloads and automated testing.

The engine must not assume that all selected items are represented by normal filesystem paths.

---

## 22. Windows Storage

Windows must support efficient native file reading and writing.

Requirements:

- Stream files directly from their original locations.
- Support large files using 64-bit offsets.
- Support positioned reads and writes.
- Avoid unnecessary temporary source copies.
- Use asynchronous or bounded blocking I/O as appropriate.
- Avoid blocking Tokio executor threads with uncontrolled synchronous operations.
- Support Unicode filenames.
- Handle long paths where supported.
- Handle inaccessible or modified files safely.

File preallocation may be used for large destination files when supported and beneficial.

Preallocation must respect available disk space.

Do not use unsafe memory mapping solely to claim higher performance.

Benchmark memory mapping against ordinary buffered streaming before adopting it.

---

## 23. Android Storage

Android must support Storage Access Framework and ContentResolver.

Selected Android files may be represented by Content URIs.

Example:

```text
content://com.android.providers.downloads.documents/...
```

Do not convert Content URIs directly into conventional filesystem paths.

Use the existing Android platform integration.

Where necessary, use:

- ContentResolver.
- ParcelFileDescriptor.
- InputStream.
- OutputStream.
- Storage Access Framework.
- MediaStore.
- JNI integration.

Prefer streaming directly from the selected content provider.

Do not copy an entire selected file into application cache before transmission unless a specific provider limitation makes it necessary.

Detect whether a provider supports seeking.

Non-seekable providers must use sequential streaming.

Persist URI access permissions when supported and required for resume.

Use a bounded blocking executor for storage operations that cannot be performed asynchronously.

Do not perform a JNI call for every individual byte or unnecessarily small buffer.

Batch platform bridge operations to reduce overhead.

Android background execution must respect platform restrictions.

Long-running background transfers may require a compliant foreground service and user-visible notification.

Do not claim background transfer support until it is implemented and tested.

---

## 24. Destination File Writing

Received data must initially be written to temporary or incomplete destination files.

Example:

```text
Vacation.mp4.dosend-part
```

Requirements:

- Never expose an incomplete file as successfully transferred.
- Support sequential writes.
- Support positioned writes for segmented transfers.
- Validate all byte ranges.
- Track committed bytes.
- Handle insufficient disk space.
- Handle permission failures.
- Handle interrupted writes.
- Prevent accidental overwriting.

After all required data has been received and verified, finalize the destination file.

Use atomic rename where supported.

If the destination provider does not support atomic rename, use an appropriate platform-specific finalization strategy.

Android app-scoped file storage does not reliably support hard links. After the received bytes pass integrity verification, reserve a collision-free final filename with exclusive creation, then rename the completed temporary file over that reservation in the same directory. This keeps publication atomic and prevents replacing an existing file.

Temporary files must be recoverable for resume or removable through explicit cleanup policies.

---

## 25. Folder Transfer

Folder transfers must preserve directory structure.

Use a manifest containing relative paths.

Do not compress entire folders into temporary archives by default.

Directory processing must support:

- Nested directories.
- Empty directories.
- Unicode names.
- Large directory trees.
- Mixed file sizes.
- Concurrent file transfer.

The receiver must validate all relative paths.

Reject:

- Absolute paths.
- Parent directory traversal.
- Invalid platform-specific filenames.
- Paths escaping the authorized destination.
- Unsafe symbolic link traversal.
- Unexpected Windows reparse-point traversal.

Symbolic links must not be followed automatically unless an explicit safe policy exists.

---

## 26. Compression

Compression must be disabled by default for ordinary file transfers.

Many common file formats are already compressed:

- JPEG.
- PNG.
- MP4.
- MKV.
- ZIP.
- RAR.
- 7z.
- APK.

Recompressing these files usually increases CPU usage without meaningful throughput improvements.

Optional compression may be evaluated for highly compressible data.

Potential algorithm:

Zstandard.

Compression must be enabled only when its estimated or measured benefit exceeds its CPU and memory cost.

Do not introduce compression into the critical path unnecessarily.

---

## 27. Integrity Verification

Use BLAKE3 for high-performance content verification.

Calculate integrity information incrementally during transfer.

Do not perform an unnecessary complete source-file read before starting transmission.

For sequential transfers:

- Update the source hash as data is read.
- Update the destination hash as data is received.
- Compare the final hashes.

For segmented transfers:

- Verify each segment independently.
- Bind each segment hash to its file ID, offset and length.
- Verify the ordered segment manifest.
- Ensure complete byte-range coverage.

Do not combine independent segment hashes and incorrectly label the result as the standard BLAKE3 hash of the complete file.

If a standard whole-file hash is required, calculate it using a correct ordered hashing implementation or a final verification pass.

Integrity verification must not unnecessarily block other active transfers.

A file must not be marked complete before its required integrity checks succeed.

---

## 28. Security

Use TLS 1.3 for encrypted communication.

Encryption must not be disabled to improve benchmark results.

Each Dosend instance must have a stable device identity.

Peer authentication must use an appropriate trust mechanism, such as:

- Previously trusted device public keys.
- Certificate fingerprint verification.
- QR-based device pairing.
- Explicit verification of unknown device identity.

Discovery metadata alone must not establish cryptographic trust.

Do not disable TLS certificate verification.

Do not blindly trust self-signed certificates received from the network.

Every upload request must be authorized using the accepted transfer session.

Session authorization must restrict:

- Sender identity.
- Recipient identity.
- Session ID.
- Authorized file IDs.
- Authorized byte ranges.
- Expiration policy.

Validate all network input.

Enforce limits on metadata sizes, concurrent requests and resource usage.

Do not expose the transfer service publicly by default.

Do not implement automatic router port forwarding.

---

## 29. Transfer Protocol

Reuse the existing Dosend control protocol.

Extend it with versioned transfer operations.

Suggested endpoints:

| Method | Endpoint | Responsibility |
|---|---|---|
| POST | /v1/transfer/request | Request transfer |
| POST | /v1/transfer/respond | Accept or decline |
| POST | /v1/transfer/session | Establish session |
| PUT | /v1/transfer/{session}/files/{file} | Stream complete file |
| PUT | /v1/transfer/{session}/files/{file}/segments/{segment} | Stream authorized segment |
| POST | /v1/transfer/{session}/batch | Stream small-file batch |
| GET | /v1/transfer/{session}/status | Retrieve status |
| POST | /v1/transfer/{session}/pause | Pause session |
| POST | /v1/transfer/{session}/resume | Resume session |
| POST | /v1/transfer/{session}/cancel | Cancel session |
| POST | /v1/transfer/{session}/complete | Verify and finalize session |

These endpoint names are illustrative.

Preserve compatibility with existing protocol conventions.

Use explicit protocol version negotiation and capability negotiation.

---

## 30. Binary Upload Format

Bulk file uploads must use raw binary payloads.

Example:

```http
PUT /v1/transfer/session-id/files/file-id
Authorization: Bearer SESSION_TOKEN
Content-Type: application/octet-stream
Content-Length: 1073741824
```

The request body contains the binary file stream.

Segment uploads must additionally specify:

- Segment identifier.
- Authorized offset.
- Segment length.
- Expected integrity metadata where applicable.

Use explicit offset and length semantics.

Do not rely on ambiguous partial PUT behavior.

All offsets, lengths and byte counters must use 64-bit integers.

Use checked arithmetic to prevent overflow.

---

## 31. Pause and Resume

The engine must support pausing and resuming transfers.

Pausing must stop scheduling new work and safely suspend or terminate active data streams.

The receiver must maintain recoverable transfer checkpoints.

Checkpoint information may include:

- Session ID.
- File ID.
- Verified byte ranges.
- Committed byte offset.
- Segment completion state.
- Source identity information.
- Destination temporary file reference.
- Integrity metadata.

Resume must continue from verified or safely committed data.

Do not blindly trust the number of bytes previously sent by the sender.

The receiver is authoritative for resumable destination state.

Before resuming, validate that the source file has not changed unexpectedly.

Non-seekable sources may require restarting the affected file.

Persist resume metadata efficiently.

Do not write checkpoint metadata to disk for every network buffer.

---

## 32. Retry and Error Recovery

Transient network failures must not automatically restart the entire transfer session.

Retry only affected files or segments where possible.

Use bounded retry policies.

Suggested initial policy:

- Maximum automatic retries: 3.
- Exponential backoff.
- Small randomized jitter.
- Cancellation-aware retry delays.

Distinguish between:

- Temporary network interruption.
- Permanent connection failure.
- Authentication failure.
- Insufficient storage.
- Source file modification.
- Source permission failure.
- Destination permission failure.
- Integrity mismatch.
- Unsupported storage capability.

Permanent failures must not be retried indefinitely.

Successful files must not be retransmitted unnecessarily.

---

## 33. Progress Tracking

Track actual transfer progress.

Required metrics:

- Total selected files.
- Completed files.
- Active files.
- Queued files.
- Failed files.
- Total known bytes.
- Bytes transmitted.
- Bytes received.
- Bytes committed.
- Current aggregate speed.
- Average speed.
- Estimated remaining time.
- Session elapsed time.
- Per-file progress.

Use receiver-confirmed progress for authoritative completion.

Sender-side bytes written into the network stack do not necessarily represent bytes committed by the receiver.

Use lightweight atomic counters or other efficient synchronization mechanisms.

Avoid locking global application state for every transferred buffer.

Progress calculation must remain independent of UI rendering.

---

## 34. Speed Measurement

Calculate throughput using actual transferred byte counts and monotonic time.

Use a rolling measurement window or exponential moving average to reduce visual instability.

Suggested speed measurement interval:

250–500 milliseconds.

Display aggregate session throughput.

Example:

```text
File A: 32 MB/s
File B: 18 MB/s
File C: 25 MB/s

Aggregate: 75 MB/s
```

Do not calculate total speed by adding stale per-file measurements from different time windows.

Do not display theoretical network link speed as actual transfer speed.

Use consistent MB/s or MiB/s units.

---

## 35. UI Integration

Native Shell must remain independent of the transfer hot path.

The transfer engine publishes lightweight application events.

Conceptual events:

```rust
pub enum TransferEvent {
    SessionCreated,
    SessionAccepted,
    TransferStarted,
    FileStarted,
    ProgressUpdated,
    FileCompleted,
    FileFailed,
    TransferPaused,
    TransferResumed,
    TransferCancelled,
    TransferCompleted,
    TransferFailed,
}
```

Progress events must be coalesced.

Suggested UI update frequency:

4–10 updates per second.

Do not publish UI events for every received network buffer.

Do not trigger a complete application rerender for every byte counter update.

The UI must remain responsive during:

- Multiple concurrent transfers.
- Large file transfers.
- Directory enumeration.
- Integrity verification.
- Network interruptions.
- Storage operations.

All file and network operations must execute outside the UI thread.

Preserve the existing Dosend visual design.

---

## 36. Resource Management

The transfer engine must use a shared resource budget.

Resource limits must cover:

- Active sessions.
- Active file workers.
- Active segment workers.
- Open file handles.
- Network connections.
- Buffer allocations.
- Pending tasks.
- Metadata queues.
- Incoming requests.

The engine must not allocate resources proportional to the total file size.

Transferring a 100 GiB file must not require 100 GiB of RAM.

Transferring thousands of files must not open thousands of file handles simultaneously.

When resources become constrained, the scheduler must reduce concurrency or apply backpressure.

Android devices must receive more conservative default resource budgets than desktop devices.

---

## 37. Performance Targets

The primary performance target is to approach the maximum sustainable throughput of the actual network and storage combination.

The engine should aim to achieve at least 85–95% of measured usable network throughput under favorable conditions when storage and CPU are not bottlenecks.

This is an engineering target, not a guaranteed benchmark.

Example theoretical network ceilings:

| Network Bandwidth | Theoretical Maximum |
|---|---:|
| 100 Mbps | 12.5 MB/s |
| 300 Mbps | 37.5 MB/s |
| 1 Gbps | 125 MB/s |
| 2.5 Gbps | 312.5 MB/s |
| 10 Gbps | 1250 MB/s |

Actual throughput will be lower due to protocol overhead, network conditions, encryption and storage limitations.

Performance requirements:

- No arbitrary default speed cap.
- No unnecessary complete-file buffering.
- No unnecessary source-file duplication.
- No unnecessary compression.
- No unnecessary per-file TLS handshakes.
- No blocking UI operations.
- No unbounded memory growth.
- Efficient concurrent file transfer.
- Adaptive large-file segmentation.
- Efficient small-file handling.

Memory and CPU targets must be validated on actual Windows and Android hardware.

---

## 38. Performance Benchmarking

Benchmark the transfer engine systematically.

First measure the available network baseline using a suitable network benchmarking tool such as iperf3.

Separately measure source read throughput and destination write throughput.

Then benchmark Dosend.

Test workloads:

| Workload | Purpose |
|---|---|
| One 1 GiB file | Basic streaming throughput |
| One 10 GiB file | Large file performance |
| One 50 GiB file | Long-running stability |
| Ten 100 MiB files | Concurrent transfer |
| One hundred 10 MiB files | Scheduling efficiency |
| One thousand 32 KiB files | Small-file overhead |
| Ten thousand mixed files | Directory scalability |
| Mixed large and small files | Scheduler fairness |

Only run workloads that fit available storage and testing resources.

Benchmark worker counts:

- 1.
- 2.
- 4.
- 8.
- 16, where appropriate.

Benchmark buffer sizes:

- 64 KiB.
- 128 KiB.
- 256 KiB.
- 512 KiB.
- 1 MiB.

Benchmark:

- Single-stream transfer.
- Concurrent file transfer.
- Segmented large-file transfer.
- Small-file batching.
- HTTP/1.1 connection pooling.
- HTTP/2 multiplexing, where supported.

Record:

- Aggregate throughput.
- Transfer duration.
- Peak memory usage.
- Average CPU usage.
- Peak CPU usage.
- Disk throughput.
- Network utilization.
- Connection count.
- Retry count.
- Integrity verification result.
- UI responsiveness.

Use release builds for performance measurements.

Do not use debug build results as representative production performance.

Do not fabricate benchmark results.

---

## 39. Runtime Testing

Test real transfers between:

- Windows and Android.
- Android and Windows.
- Windows and Windows, when available.
- Android and Android, when available.

Verify:

- Transfer request acceptance.
- Transfer request rejection.
- Single-file transfer.
- Multiple concurrent file transfers.
- Large-file segmentation.
- Folder transfer.
- Empty files.
- Unicode filenames.
- Long filenames.
- Text transfer.
- Unknown file sizes.
- Non-seekable Android content providers.
- Pause and resume.
- Cancellation.
- Network interruption.
- Automatic retry.
- Insufficient storage.
- Destination filename conflicts.
- Integrity mismatch.
- Unauthorized requests.
- Duplicate requests.
- Concurrent sessions.
- Application shutdown.

Verify that received file contents exactly match the source data.

---

## 40. Android Emulator Testing

The Android Emulator may be used for functional integration testing.

The emulator may require development-only ADB port forwarding or reverse forwarding.

Do not hardcode emulator-specific network addresses into production code.

The emulator is suitable for validating:

- Transfer protocol correctness.
- Android storage integration.
- File selection.
- Incoming notifications.
- Concurrent transfer behavior.
- Progress updates.
- Pause and resume.
- Error handling.

Emulator throughput must not be treated as representative physical Android Wi-Fi performance.

Final network performance benchmarks should use real devices connected through an actual local network.

---

## 41. Suggested Module Structure

```text
src/
├── network/
│   ├── discovery/
│   ├── control/
│   ├── protocol/
│   ├── transport/
│   │   ├── http/
│   │   ├── tls/
│   │   └── connection_pool/
│   └── security/
│
├── transfer/
│   ├── engine/
│   ├── manager/
│   ├── session/
│   ├── manifest/
│   ├── scheduler/
│   ├── concurrency/
│   ├── queue/
│   ├── sender/
│   ├── receiver/
│   ├── segmentation/
│   ├── batching/
│   ├── streaming/
│   ├── buffers/
│   ├── integrity/
│   ├── progress/
│   ├── resume/
│   ├── retry/
│   ├── events/
│   └── metrics/
│
├── storage/
│   ├── provider/
│   ├── reader/
│   ├── writer/
│   ├── capabilities/
│   ├── windows/
│   └── android/
│
├── platform/
├── domain/
├── app/
└── ui/

tests/
├── protocol/
├── transfer/
├── storage/
├── security/
└── integration/

benches/
├── streaming/
├── concurrency/
├── segmentation/
└── batching/
```

This structure is illustrative.

Extend the existing project structure rather than replacing it unnecessarily.

Automatically split modules when responsibilities grow.

No maintained Rust source file may exceed 600 lines.

---

## 42. Configuration

Suggested conceptual configuration:

```toml
[transfer]
transport = "https"
adaptive_concurrency = true
speed_limit = 0
compression = false
integrity_algorithm = "blake3"
resume_enabled = true

[transfer.desktop]
initial_workers = 4
min_workers = 1
max_workers = 16
buffer_pool_mib = 64
max_segments_per_file = 8

[transfer.android]
initial_workers = 3
min_workers = 1
max_workers = 8
buffer_pool_mib = 24
max_segments_per_file = 4

[transfer.streaming]
buffer_kib = 256
connection_reuse = true

[transfer.segmentation]
enabled = true
threshold_mib = 128
segment_mib = 16
adaptive = true

[transfer.batching]
enabled = false
small_file_threshold_kib = 64
target_batch_mib = 2

[transfer.retry]
max_attempts = 3

[transfer.progress]
ui_update_interval_ms = 200
speed_sample_interval_ms = 500

[transfer.security]
tls_required = true
peer_verification_required = true
session_authentication_required = true
```

A speed limit of zero means no application-imposed throughput cap.

It does not disable resource limits or network congestion control.

These settings are initial defaults.

Tune them using measured performance.

---

## 43. Implementation Phases

### Phase 1 — Secure Transfer Foundation

- Reuse existing device communication.
- Implement accept and decline responses.
- Implement authenticated transfer sessions.
- Implement manifest validation.
- Implement platform storage abstractions.
- Implement TLS peer verification.

### Phase 2 — Single File Streaming

- Implement binary upload.
- Implement streaming source reader.
- Implement streaming destination writer.
- Implement temporary destination files.
- Implement integrity verification.
- Verify real Windows-to-Android transfers.
- Verify real Android-to-Windows transfers.

### Phase 3 — Concurrent File Transfer

- Implement transfer queue.
- Implement bounded worker pool.
- Implement concurrent uploads.
- Implement connection pooling.
- Implement shared buffer budgets.
- Implement aggregate progress tracking.

### Phase 4 — Adaptive Performance

- Implement throughput monitoring.
- Implement adaptive concurrency.
- Implement receiver backpressure.
- Implement resource monitoring.
- Benchmark concurrency and buffer configurations.

### Phase 5 — Large File Optimization

- Implement capability negotiation.
- Implement segmented parallel transfer.
- Implement positioned reads and writes.
- Implement segment integrity verification.
- Implement dynamic segment scheduling.

### Phase 6 — Folder and Small File Optimization

- Implement recursive directory manifests.
- Implement safe destination path handling.
- Implement empty directory support.
- Implement small-file batching.
- Benchmark large file collections.

### Phase 7 — Reliability

- Implement pause and resume.
- Implement persistent checkpoints.
- Implement cancellation synchronization.
- Implement partial transfer recovery.
- Implement bounded retries.
- Implement interrupted session recovery.

### Phase 8 — Production Optimization

- Benchmark real devices.
- Profile CPU usage.
- Profile memory allocations.
- Profile storage bottlenecks.
- Optimize hot paths.
- Tune default configurations.
- Validate security.
- Validate long-running stability.

Each phase must be tested before dependent functionality is introduced.

---

## 44. Development Rules

Follow AGENTS.md and all existing Dosend specifications.

Mandatory rules:

- Use Rust for the core transfer engine.
- Preserve Native Shell for the application UI.
- Prefer established high-performance libraries.
- Reuse existing networking and storage components.
- Avoid unnecessary custom implementations.
- Maintain modular source organization.
- Limit maintained Rust source files to 600 lines.
- Use bounded asynchronous execution.
- Never block the UI thread.
- Never fake transfer progress.
- Never fake successful file delivery.
- Never fabricate performance results.
- Preserve existing application functionality.
- Use rust-i18n for English and Vietnamese UI strings.
- Update relevant specifications after implementation.

Performance optimizations must be justified by measurements or clearly documented architectural requirements.

---

## 45. Definition of Done

The File Transfer Engine is complete when:

- Devices can transfer real files without Internet access.
- Windows and Android can transfer files in both directions.
- Multiple files can be transmitted concurrently.
- Transfer concurrency adapts to actual resource conditions.
- Suitable large files can use parallel segmented transfers.
- Unsupported storage providers fall back safely to sequential streaming.
- Files larger than available RAM can be transferred.
- Folder structure is preserved.
- Small-file workloads are handled efficiently.
- Network connections are reused.
- Memory usage remains bounded.
- CPU usage remains reasonable.
- The application UI remains responsive.
- Transfer progress reflects real data movement.
- Transfer speed reflects measured throughput.
- Pause, resume and cancellation work correctly.
- Interrupted transfers can recover safely.
- Received files pass integrity verification.
- Unauthorized transfers are rejected.
- TLS peer verification is enforced.
- Existing Dosend functionality remains operational.
- Real runtime tests have been completed.
- Performance benchmarks have been documented.
- Relevant specifications have been updated.

The final implementation must prioritize maximum sustainable aggregate throughput, efficient resource utilization, reliable file delivery and secure offline operation.

---

## Current implementation status (2026-12-05)

The accepted-request data plane now streams actual file bytes over TLS 1.3. Uploads use a session-scoped response token, an explicit accepted decision, a bounded 256 KiB read/write buffer, a trailing BLAKE3 digest, temporary destination files, no-overwrite publication, and real byte progress. The Windows sender has a bounded pool of up to four file workers. Android Content URIs are opened through the existing JNI/ContentResolver adapter, and Android receives into app-scoped Dosend storage.

Windows verification covers a real loopback TLS request followed by six binary file uploads, acceptance gating, digest checking, and final destination contents. This does not verify Android runtime or interoperability.

The engine is still incomplete against this full specification: folder enumeration/transfers, adaptive scheduling, segmented large-file transfer, connection reuse, pause/resume/cancellation, retries/recovery, performance benchmarks, and real Android runtime tests are not implemented or verified. Selected Android storage behavior is source-level only in this follow-up. Do not describe the full engine as complete.
