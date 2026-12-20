# Dosend — Device Discovery Specification

**Status:** Implemented in the shared source; Windows verification only, cross-platform runtime verification remains incomplete  
**Target:** Windows, macOS, Linux, Android and iOS  
**Stack:** Native Shell (NSH), Rust, rust-i18n  
**Scope:** Real local-network discovery, device identity, reachability and reactive UI integration.

## 1. Objective

Replace the mock nearby-device list with real discovery of other Dosend instances on the local network. Devices must discover one another without Internet access, an account, a central server or manual IP configuration under normal network conditions.

This specification covers local discovery, including LAN, Windows/Android BLE bootstrap and optional native Wi-Fi Direct. It does not implement hotspot creation. Device QR cards can be imported into the Connected list; discovery still determines reachability.

## Actual implementation and verification — 2026-12-07

Production nearby-device lists use the shared `DiscoverySnapshot`; startup does not seed demo peers. On first app launch, one local profile is written to NSH local storage with a stable UUIDv4 UID, OS-prefixed display name plus the UID's first eight characters, platform, and device kind. That UID is also the authenticated discovery/network identity; renaming updates the same profile without changing the UID. Existing installations migrate their prior network UUID and saved device name into the profile. The Rust service provides a persisted TLS certificate identity, `_dosend._tcp.local.` DNS-SD, a TLS identity/data listener on TCP 53318 (ephemeral fallback if occupied), pinned fingerprint/protocol verification, a bounded deduplicating registry, manual literal-IP probing, network/interface refresh and visibility/name controls. Endpoint candidates cover private/link-local IPv4 and IPv6 while retaining IPv6 scope. A bounded UDP multicast/broadcast fallback merges candidates into the same registry; TLS identity verification still decides Online status.

Device QR cards contain stable identity metadata and are saved locally when imported. They carry no expiring invitation or transfer authorization. A matching TLS-verified discovery result is required for a local route.

Devices → Show my QR displays the current device card. Connect opens the native image picker and saves a valid card to Devices → Connected. See [QR cards](qr-pairing.md).

The NSH Android adapter retains scoped local-network permission and multicast-lock handling. Its current source path has not been built or runtime-verified by the agent. Per `AGENTS.md`, only Windows is verified during development; Android, iOS, macOS and Linux runtime behavior remains owner verification. Exact Windows test coverage is recorded in [device discovery testing](../testing/device-discovery.md).

The verified TLS device-info response lists `tcp-tls-v1` and `transport-negotiation-v1`. Native Windows/Android radio discovery is a separate bootstrap path; it does not replace the authenticated local TCP endpoint or peer verification. A separate authenticated capability request confirms the current TCP endpoint before transfer selection.

Windows discovery and transfer checks include real TCP/TLS peers and protocol framing; current results are recorded in [transfer-request verification](../testing/transfer-requests.md) and [progress](../progress.md).

## Unified authenticated routes

The registry now groups observations by the authenticated device UUID and requires the same TLS fingerprint for every merged route. Only exact candidate endpoints that pass the TLS identity probe are published as selectable `ConnectionCandidate`s. It retains up to eight verified local-network routes per device, ranks them by measured probe latency, and removes a route only after all discovery sources advertising it disappear or expire. A failed provider removes only its own observation. Matching display names or IPs never merge different identities; a UUID/fingerprint conflict disables all routes.

The tag renderer supports localized labels for Local network, Wi-Fi Direct, Ethernet, hotspot and USB-network candidates. mDNS, the bounded UDP fallback, manual local IP and QR flow supply verified local-network candidates; Windows and Android also have native BLE/Wi-Fi Direct bootstrap adapters. Windows Wi-Fi Direct discovery is now opt-in and defaults off because the owner observed Wi-Fi lag while Network Server was running; changing the setting safely restarts the service. LAN discovery and transfer remain available with Wi-Fi Direct disabled. This pass has not independently reproduced or measured the adapter impact. Hotspot creation and physical-interface-specific route classification remain unimplemented. See [native discovery prerequisites](../networking/native-discovery-prerequisites.md).

## Reciprocal discovery follow-up — 2026-12-03

After a successful peer probe, the app introduces its actual public identity and local listener endpoints to that peer over the same pinned TLS route. The receiving controller verifies the reverse UUID/certificate/endpoint before adding it Online. This can restore Android's Windows row when emulator multicast only works in the other direction; it requires reachable reverse unicast and updated apps. Nothing is forced Online. Windows real TLS tests pass; Android runtime remains owner verification. See [current verification](../testing/request-decisions.md).

## Emulator development routing follow-up — 2026-12-03

Windows debug builds can prepend an explicitly configured loopback tunnel for a specific advertised UUID using DOSEND_DEV_ROUTES. Normal UUID/protocol/certificate verification still determines Online, and the production request client uses the checked route. Release builds do not read this configuration. A repeated advertisement now preserves any still-advertised endpoint that already passed verification, rather than comparing only the first address. See [Windows emulator development](../platform/windows-emulator-development.md) for the opt-in launcher, cleanup and current verification limits.

## 2. Implementation rules

- Read AGENTS.md, existing specs, Cargo.toml, Cargo.lock and existing NSH integration before changing code.
- Use Rust and the installed NSH version. Verify actual APIs rather than inventing component names or bridge methods.
- Reuse official NSH components and existing Dosend design tokens.
- Preserve the approved dark blue-violet design and desktop/mobile layouts.
- Keep every maintained Rust source file at or below 600 lines. Split by responsibility, not arbitrary line count.
- Add dependencies only when used; verify Android and Windows compatibility.
- Never block the UI thread with network, filesystem or JNI operations.
- Update existing specifications and progress documentation with actual results after implementation.

## 3. Requirements and priorities

| ID | Requirement | Priority |
|---|---|---|
| D01 | Advertise a real Dosend service | P0 |
| D02 | Discover and resolve peers using mDNS/DNS-SD | P0 |
| D03 | Verify peer protocol and reachability | P0 |
| D04 | Maintain a deduplicated shared registry | P0 |
| D05 | Reactively update all device lists | P0 |
| D06 | Handle network changes and peer expiry | P0 |
| D07 | Support manual IP and port | P0 |
| D08 | UDP multicast/broadcast fallback | P1 — implemented |
| D09 | Android native NSD adapter if necessary | P0 conditional |
| D10 | English/Vietnamese localization | P0 |
| D11 | Visibility toggle and clean shutdown | P0 |
| D12 | QR cards | Stable device card generation and local image import into Connected; runtime verification is Windows-only |

P0 defines the initial real-discovery milestone. P1 behavior is implemented where marked, but source support does not imply runtime verification on every platform. Do not enable duplicate discovery mechanisms unnecessarily.

## 4. Architecture

```mermaid
flowchart TD
  UI[NSH Home / Devices / Send draft] --> S[Shared reactive state]
  S --> C[Discovery controller]
  C --> R[Device registry]
  M[mDNS provider] --> R
  U[UDP fallback provider] --> R
  I[Manual IP provider] --> R
  R --> V[Bounded peer verifier]
  V --> R
  N[Platform network monitor] --> C
  C --> M
  C --> U
  C --> H[Local identity HTTPS endpoint]
```

The controller owns discovery lifecycle. Providers produce observations; they do not mutate UI state. The registry is the single source of truth for peers. Verification produces reachability results, not automatic trust. UI consumes immutable snapshots or coalesced events on the supported NSH UI dispatcher.

## 5. Suggested module layout

```text
src/
  discovery/
    mod.rs
    controller.rs
    model.rs
    identity.rs
    registry.rs
    events.rs
    config.rs
    verifier.rs
    providers/
      mod.rs
      mdns.rs
      udp.rs
      manual.rs
    lifecycle.rs
  network/
    identity_server.rs
    identity_client.rs
    tls.rs
    interfaces.rs
  platform/
    windows/
      network_monitor.rs
    android/
      network_monitor.rs
      nsd.rs
      multicast_lock.rs
  ui/
    components/device_list/
    state/discovery.rs
locales/
  en.yml
  vi.yml
```

Adapt to the existing architecture; do not create duplicate modules. Android host-side Kotlin/Java glue is permitted only where required by platform APIs and the existing NSH bridge. Business logic stays in Rust.

## 6. Dependencies

| Crate | Purpose |
|---|---|
| mdns-sd | Primary DNS-SD registration and browsing |
| tokio | Async tasks, sockets, timeouts and channels |
| tokio-util | CancellationToken, if needed |
| socket2 | Fallback multicast/broadcast socket options |
| if-addrs | Candidate interface enumeration |
| uuid | Stable installation identity |
| serde / serde_json | Bounded identity messages |
| axum | Minimal identity endpoint |
| reqwest | Peer identity client |
| rustls / rcgen | TLS identity and certificates |
| tracing | Structured diagnostics |
| rust-i18n | Localization |
| jni / windows | Platform integration only where needed |

Reuse existing runtime and TLS dependencies. Do not install every candidate by default. Confirm TLS provider features and cross-compilation support. No crate version is mandated without inspecting the project lockfile.

## 7. Device identity

Generate a random UUID v4 once per installation and persist it atomically in application-private configuration. Do not derive identity from MAC address, IP address, hardware serial or account name. Persist a separate TLS keypair and certificate in private storage. Reuse them across launches; never advertise the private key.

Device name is editable and defaults to the current OS platform name followed by an eight-character random UUID suffix (for example, `Windows-AB12CD34`). Save the generated name in local application storage so it remains stable across launches; Settings can rename it and persist the new value locally. Limit it to 64 Unicode scalar values and reject control characters. Device type is a hint, not a security attribute. Reinstallation or deliberate identity reset may generate a new ID.

```rust
// Illustrative domain model; adapt to existing project types.
struct DeviceIdentity {
    id: uuid::Uuid,
    name: String,
    platform: Platform,
    kind: DeviceKind,
    protocol_major: u16,
    protocol_minor: u16,
    certificate_fingerprint: [u8; 32],
}
```

Platforms: windows, android, linux, macos, ios, unknown. Types: desktop, laptop, phone, tablet, unknown. Unknown future enum values must not crash parsing.

## 8. Primary mDNS / DNS-SD protocol

Service type: `_dosend._tcp.local.`

Standard mDNS transport: UDP 5353; IPv4 multicast 224.0.0.251; IPv6 multicast ff02::fb with appropriate interface scope.

Advertise only after the identity server is listening. Prefer TCP port 53318 as a proposed Dosend default, but allow a configured or OS-assigned fallback port if occupied. Advertise the actual bound port, not a hardcoded value. Avoid taking over another process's socket.

| DNS record | Content |
|---|---|
| PTR | Dosend service instance |
| SRV | Hostname and actual TCP port |
| TXT | Compact identity hints |
| A / AAAA | Reachable interface addresses |

Suggested TXT fields:

```text
id=<installation UUID>
name=<UTF-8 display name>
os=windows
kind=desktop
pv=1.0
tls=1
fp=<SHA-256 certificate fingerprint in hex>
```

Use a stable unique instance name derived from the installation ID. Keep each TXT entry within DNS-SD limits (255 bytes including key and separator); enforce byte limits for Unicode values. Treat all TXT fields as untrusted hints. Do not advertise filenames, paths, clipboard content, usernames beyond the chosen display name, tokens or private keys.

### 8.1 Provider behavior

1. Create one discovery daemon per controller lifecycle.
2. Register the service using the actual server port and suitable interface addresses.
3. Browse the Dosend service type continuously while discovery is enabled.
4. Resolve service records into endpoint candidates.
5. Ignore local identity and invalid records.
6. Emit upsert/remove events to the registry.
7. Handle record updates, multiple addresses and service-name conflicts.
8. Unregister and stop browsing on shutdown or visibility change as appropriate.

Use actual mdns-sd event variants from the installed version. Bridge blocking receiver APIs using a dedicated worker or supported async receiver; never block the UI or an async runtime worker indefinitely.

### 8.2 Interfaces

Support Wi-Fi and Ethernet, IPv4 and IPv6 where verified. Exclude loopback and unspecified addresses from advertisements. Preserve interface scope for IPv6 link-local addresses. Do not indiscriminately exclude VPN or virtual adapters by name; apply configurable interface policy and prefer active local interfaces. Do not send discovery to the public Internet. Do not assume every address on a private subnet is a Dosend device.

## 9. Identity endpoint and verification

Implement a minimal HTTPS endpoint, proposed `GET /v1/device/info`. It returns bounded JSON and does not expose file access or upload routes.

```json
{
  "device_id": "550e8400-e29b-41d4-a716-446655440000",
  "device_name": "Desktop PC",
  "platform": "windows",
  "device_type": "desktop",
  "protocol_major": 1,
  "protocol_minor": 0,
  "capabilities": ["discovery"]
}
```

Use a self-signed per-installation certificate for local discovery. For mDNS/UDP candidates, validate the presented certificate against the advertised fingerprint using a narrowly scoped TLS verifier that still verifies handshake signatures and proof of key possession. Never globally disable certificate validation. Match the returned device ID with the advertised ID and reject incompatible protocol major versions.

An advertised fingerprint is itself unauthenticated. A successful probe means the endpoint responds consistently with its discovery advertisement, not that the peer is trusted or that MITM is impossible. Future pairing must establish trust through explicit fingerprint comparison, QR or another authenticated channel. Persist trusted fingerprints only after explicit pairing, not merely discovery. If a known trusted ID presents a different fingerprint, surface a conflict and never silently replace the trusted key.

For manual IP without an expected fingerprint, use a separate untrusted identity-probe flow with explicit certificate capture and proof of possession; show the fingerprint and do not mark the peer trusted. If a safe scoped verifier cannot be implemented with the chosen TLS stack, report the blocker rather than using an insecure global client.

Bound response bodies (suggested 8 KiB), reject redirects, use literal validated candidate IPs, enforce timeouts and limit concurrency. Do not follow peer-supplied URLs or initiate arbitrary public-network requests. Discovery endpoint must not expose secrets. Limit requests and connections; bind only to intended interfaces where practical.

## 10. UDP fallback protocol (P1)

Use a separate application-specific UDP port, proposed 53319, and an administratively scoped IPv4 multicast group, proposed 239.255.53.19. These are design defaults, not registered Dosend assignments. Make them configurable and handle conflicts. IPv4 broadcast is optional and limited to eligible local interfaces. Use TTL 1 for multicast.

```json
{
  "magic": "DOSEND",
  "version": 1,
  "type": "discover",
  "nonce": "random-request-id",
  "device_id": "installation-uuid"
}
```

A visible peer may send a bounded unicast response to the source IP/port containing the nonce, ID, display name, platform, actual HTTPS port and certificate fingerprint. Use the packet source address as a candidate, not an arbitrary address supplied in JSON. Limit datagrams to 1200 bytes, reject malformed or oversized packets, ignore self messages, rate-limit per source and globally, and avoid amplification. Never reply to multicast with multicast responses. Randomize response timing slightly to reduce bursts.

Activate fallback after an initial discovery window with no verified peers, on explicit refresh, or when mDNS reports an error. Suggested maximum three requests per refresh with jitter and backoff. Do not run a permanent high-frequency broadcast loop. Merge observations with mDNS by identity and fingerprint. UDP is not a solution for AP isolation or every multicast restriction.

## 11. Manual IP connection

Provide a localized dialog with IP address, port (default 53318), Connect, Cancel and inline validation. Accept IPv4 and IPv6 literals, including supported IPv6 scope identifiers. Reject unspecified, multicast, broadcast, loopback/self endpoints and addresses outside permitted local network policy. Validate port 1–65535. Do not scan subnets or arbitrary port ranges.

Run a bounded identity probe; show connecting, success, incompatible protocol, timeout, permission denied and unreachable states. Insert a successful peer into the same registry with Manual source. Preserve current file draft and device selection unless the user explicitly changes them. Manual IP is not a separate transfer engine.

## 12. Registry and data model

```rust
struct PeerRecord {
    identity: DeviceIdentity,
    endpoints: Vec<PeerEndpoint>,
    sources: Vec<DiscoverySource>,
    reachability: Reachability,
    trust: TrustState,
    last_seen: std::time::Instant,
}
```

Suggested reachability states: Resolving, Verifying, Online, Unreachable, Offline, Incompatible, Conflict. Trust states: Unpaired, Trusted, IdentityChanged. Keep trust separate from reachability. Endpoint records track address, port, interface scope, source, expiry and last probe result.

Registry key is device ID with fingerprint conflict detection. Same ID and same fingerprint across IPv4/IPv6 or providers merges into one row. Same ID with different fingerprint is a conflict, not an ordinary merge. Remove only the expired observation when one source disappears; retain other valid observations. Ignore own ID and prevent self-connections. Use monotonic time for expiry.

Prefer a single registry actor or serialized mutation path. Publish only meaningful changes. Sort deterministically by reachability, normalized display name and ID. Do not reorder on every heartbeat. Cap registry size (suggested 256 peers), endpoint count (8 per peer), and pending verification queue (128); evict stale untrusted observations first. Never silently evict persisted trust records.

## 13. Lifecycle and scheduling

```text
Stopped -> Starting -> Browsing -> Stopping -> Stopped
                       |    ^
                       v    |
                    Degraded
```

Startup: load identity, enumerate interfaces, bind server, register service, browse, verify candidates. If server fails, do not advertise an unusable endpoint. Discovery may still browse with a clear degraded status. Network unavailable is not equivalent to zero devices found.

On network change, debounce events, increment a network generation, cancel obsolete probes, refresh interfaces and re-register/rebrowse as needed. Ignore late events from previous generations. On clean exit, unregister service, stop browsing, cancel workers and release sockets/locks. On Android background, follow OS lifecycle and suspend discovery when appropriate; do not promise continuous background availability without a separately designed foreground service.

Suggested initial tunables (not measured benchmarks):

| Setting | Default |
|---|---|
| Initial discovery window | 3 seconds |
| Connect timeout | 2 seconds |
| Total probe timeout | 4 seconds |
| Concurrent probes | 4 |
| UI event coalescing | 100 ms |
| Network change debounce | 500 ms |
| Manual refresh cooldown | 2 seconds |
| Fallback observation expiry | 30 seconds |
| Offline row retention | 30 seconds |

Honor actual mDNS TTL and provider removal events. A single failed probe should not immediately erase a peer with valid observations. Use bounded retry with backoff; do not ping every peer every second. Reverify before a future transfer. Tune timings from real tests.

Visibility off stops advertisements and UDP responses; it does not necessarily stop browsing. Define separate discovery enable/disable and visibility settings. Clearly indicate whether direct IP connections remain possible; for a strict invisible mode stop accepting new identity requests as well. No silent background discovery after explicit disable.

## 14. Windows platform integration

- Verify Windows 10/11 socket behavior and coexistence with existing mDNS services.
- Handle Windows Firewall blocking inbound TCP/UDP. Provide instructions for a narrowly scoped private-network application rule; never disable firewall or open unrestricted public-network access.
- Monitor network changes using existing supported OS APIs or a bounded fallback monitor.
- Test Wi-Fi, Ethernet, multiple adapters, VPN, sleep/resume and address changes.
- Use normal user privileges where possible. Do not require administrator rights for ordinary discovery.

## 15. Android platform integration

Inspect the actual Android manifest, target SDK, NSH host and Rust/JNI bridge. Verify `INTERNET`, `ACCESS_NETWORK_STATE`, and when needed `ACCESS_WIFI_STATE` and `CHANGE_WIFI_MULTICAST_STATE`. Check current target-specific local-network permission requirements; request only permissions actually needed. Do not request location or broad storage access just for ordinary LAN discovery without a verified platform requirement.

Try mdns-sd on a real Android device first. If raw multicast is filtered, acquire `WifiManager.MulticastLock` only while required, using balanced lifecycle ownership and guaranteed release. If mdns-sd remains unreliable, implement a native `NsdManager` adapter for DNS-SD registration and discovery. Convert the shared service type to the exact Android API format and normalize events into the same Rust provider interface. Do not run both Android mDNS implementations simultaneously unless justified and tested.

Handle registration, resolution, cancellation, duplicate callbacks, permission denial, network loss, activity recreation and app background/foreground. Avoid retaining stale Activity references. JNI callbacks must be nonblocking and safely dispatched into Rust. Use Android connectivity callbacks where available. Emulator networking may isolate multicast; emulator-only success or failure is not proof of physical-device interoperability.

## 16. UI integration

Replace production mock devices in Home, Devices and Send/Selected Files with one shared registry. Keep fixtures only in explicit demo/test mode. Never display fake devices when discovery returns no results.

### 16.1 Device row

Reuse existing dark blue-violet cards, device icons, rounded surfaces and selected-state styling. Display device name, platform, preferred reachable IP and status. Use platform-specific icons and localized accessible labels. Truncate long names; preserve Unicode. Device ID is the selection key, never list index or IP address.

### 16.2 Screen states

| State | English | Vietnamese |
|---|---|---|
| Starting | Starting discovery… | Đang khởi động tìm thiết bị… |
| Browsing | Finding nearby devices… | Đang tìm thiết bị ở gần… |
| Empty | No nearby devices found | Không tìm thấy thiết bị ở gần |
| Network unavailable | No network connection | Không có kết nối mạng |
| Degraded | Discovery is limited | Tính năng tìm thiết bị bị hạn chế |
| Online | Online | Trực tuyến |
| Verifying | Checking connection… | Đang kiểm tra kết nối… |
| Offline | Offline | Ngoại tuyến |
| Incompatible | Incompatible version | Phiên bản không tương thích |
| Conflict | Device identity changed | Danh tính thiết bị đã thay đổi |
| Manual | Connect manually | Kết nối thủ công |
| Refresh | Refresh | Làm mới |

Empty-state guidance: connect both devices to the same local network, open Dosend, check visibility and firewall, or enter IP manually. Do not show an endless loading spinner after the initial discovery window; background browsing can continue while showing empty or populated state.

### 16.3 Send flow

Keep selected files/folders/text intact when devices appear or disappear. Select only a reachable compatible peer. If a selected peer becomes unavailable, retain its identity and display a warning; disable Send until it becomes eligible or another peer is selected. Never automatically select a different recipient. Do not mark unpaired peers as trusted. Existing Send behavior remains explicitly simulated until real transfer is implemented.

### 16.4 Settings and local device

Display actual local device name, platform, listening port, current local addresses, discovery state and visibility. Provide editable name and visibility toggle. Refresh advertisement on name change. Persist settings atomically. Avoid exposing private keys or unnecessary network details.

## 17. Internationalization

Use existing rust-i18n setup; add it only if absent. Maintain English and Vietnamese locale files with identical key coverage. Suggested keys:

```text
discovery.starting
discovery.scanning
discovery.empty
discovery.network_unavailable
discovery.degraded
discovery.refresh
discovery.manual_connect
discovery.invalid_ip
discovery.invalid_port
discovery.timeout
discovery.permission_denied
discovery.identity_conflict
discovery.device_count_one
discovery.device_count_many
device.status.online
device.status.offline
device.status.verifying
device.status.incompatible
device.visibility
```

Translate at presentation time, not in domain models. Language switching must refresh visible labels without restarting discovery, losing selection or resetting drafts. Do not translate device names, IPs, IDs or protocol values. Verify interpolation and English singular/plural behavior against installed rust-i18n APIs.

## 18. Security and privacy

Local networks are untrusted. Validate every incoming DNS/UDP/HTTP field. Bound allocations, queues, parsing, response sizes and task counts. Never execute peer-supplied commands, access peer-supplied paths or expose file endpoints in this milestone. Do not automatically trust discovered peers. Do not disable TLS verification globally. Avoid logging full identifiers, certificates, network addresses or user-chosen names by default; detailed local diagnostics must be opt-in. No telemetry or Internet requests are required. Handle spoofing, duplicate IDs and certificate changes explicitly. Future transfer authorization is a separate specification.

## 19. Performance targets

These are engineering targets, not existing benchmarks: first verified peer within 3 seconds on a healthy LAN in typical conditions; responsive UI during discovery; no unbounded memory growth; no continuous busy loop; no per-frame network requests. Aim for UI updates within 100–200 ms of registry changes. Measure discovery latency, CPU, memory, packet count and Android battery impact before claiming performance. Avoid adding an extra runtime if one already exists.

## 20. Test plan

### Unit tests

- Stable identity persistence and malformed configuration recovery.
- TXT parsing, Unicode byte limits, missing/unknown fields and invalid ports.
- Self filtering, duplicate endpoints, multiple providers, fingerprint conflict.
- TTL expiry, source removal, stable ordering and registry capacity.
- Protocol compatibility, malformed UDP packets and nonce matching.
- Manual IP validation, IPv6 scope and local-network policy.
- Cancellation, late generation events and retry limits.
- Locale key parity and dynamic labels.

### Integration tests

Use isolated local fixtures with explicit test mode. Test identity endpoint, bounded response handling, TLS fingerprint mismatch, invalid certificate handshake, redirect rejection, timeout and protocol mismatch. Test two separate identities on one machine where socket configuration permits; this does not replace cross-device tests. Test mDNS registration/browse/remove and UDP fallback on a controlled LAN.

### Physical-device matrix

| Scenario | Expected result |
|---|---|
| Windows ↔ Android on same Wi-Fi | Both discover and verify each other |
| Windows Ethernet ↔ Android Wi-Fi on same LAN | Discover if router bridges clients |
| Android hotspot with Windows connected | Discover if local peer traffic permitted |
| App closed normally | Peer removed or marked offline |
| Wi-Fi disabled abruptly | Peer expires within configured policy |
| IP changes / network switches | Old endpoint invalidated, new one resolved |
| Duplicate name | Distinct IDs remain separate |
| Same ID, different certificate | Conflict, no silent merge |
| mDNS blocked | Fallback/manual IP works if unicast permitted |
| AP isolation | Clear failure guidance, no false online status |
| Firewall denies TCP | Discovered but unreachable |
| Android background/resume | Correct lifecycle and rediscovery |
| EN/VI switch | Labels update, registry and draft preserved |

Capture actual logs and screenshots of populated, empty, offline and manual-connect states. Record hardware, OS, network type and measured discovery time. Do not fabricate results. Android emulator tests supplement but do not replace physical-device verification.

## 21. Implementation sequence

1. Audit existing code, NSH APIs, dependencies and mock data locations.
2. Implement persistent identity, configuration and minimal HTTPS endpoint.
3. Implement registry, provider contract and bounded verifier with tests.
4. Implement mDNS registration and browsing on Windows.
5. Integrate Android mDNS and required platform lifecycle handling.
6. Connect registry to all existing UI device lists and remove production fixtures.
7. Implement manual IP, visibility controls and localization.
8. Verify Windows/Android interoperability on physical devices where available.
9. Implement UDP fallback and test under multicast restrictions.
10. Update specs, test evidence and progress documentation.

Do not postpone security validation until file transfer is implemented. Do not implement unrelated transfer features in this task.

## 22. Build and documentation

Run applicable project commands: `cargo fmt --all`, `cargo check`, `cargo test`, and Clippy for supported targets. Build and launch Windows and Android using the existing documented NSH commands, including `nsh run --target android` where applicable. Use the installed SDK adb executable if PATH is missing. Do not reinstall a working SDK unnecessarily.

Update this specification to reflect actual implemented protocol, ports, crates, platform limitations and deviations. Update existing architecture, UI, testing and progress specs rather than duplicating documentation. Record what is real versus simulated, test commands, outcomes and blockers.

## 23. Definition of done

- [x] Persistent installation UUID, TLS key/certificate and local identity endpoint implemented.
- [ ] mDNS advertisement and discovery verified mutually on Windows and Android; one unstable Windows observation of an Android emulator candidate is recorded above.
- [x] Shared registry implements deduplication, expiry and fingerprint conflict handling; unit coverage passes.
- [x] Scoped TLS fingerprint/protocol verification and manual untrusted probe implemented; no peer is automatically trusted.
- [x] Production Home, Devices and Send lists consume the real shared snapshot with no mock fallback.
- [x] Manual local IP/port probing and visibility/name controls implemented.
- [ ] Network-change recovery is periodic polling; explicit clean controller shutdown is not yet wired to app termination.
- [x] Android API 37 local-network permission request and foreground/background multicast-lock lifecycle verified on the emulator.
- [x] English and Vietnamese discovery labels added.
- [x] Existing file/folder/text draft behavior remains covered by passing library tests.
- [x] Unit/integration test results and runtime evidence recorded; default `cargo test` has the example compile blocker described above.
- [ ] UDP fallback (P1) is pending.
- [ ] Physical Windows/Android interoperability remains unverified; emulator results are not a substitute.
- [x] Relevant specs updated; maintained Rust files are <= 600 lines.

## 24. Open decisions and limitations

The implementation uses NSH 0.7.2, `mdns-sd` 0.22.x, TCP 53318 with an OS-assigned fallback, and the documented TXT fields above. Discovery currently resolves IPv4 candidates only; IPv6 is accepted only for scoped manual endpoints. Emulator NAT produced an unreachable Android address and inconsistent mDNS observations, so this milestone must not be called cross-platform complete until a physical Windows/Android pair is tested. QR pairing, authenticated trust establishment, UDP fallback, file transfer and continuous background service remain deferred.
