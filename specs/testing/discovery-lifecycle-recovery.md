# Android/Windows discovery audit — 2026-12-09

## Scope and interpretation

The owner reports that both apps show no network error yet do not discover each
other. A Running network service means a local listener and discovery provider
were created; it is not proof that advertisements reach the other device or that
its TLS identity can be verified. Discovery candidates remain untrusted until TLS
verification succeeds. No validation or firewall protection has been disabled.

Review covered shared mDNS/UDP/controller code, Android Rust JNI and Java bridges,
and Windows native providers. Android device/emulator inspection and Android target
builds were not performed, following AGENTS.md. The existing APK at `.nsh/out/Dosend.apk`
is dated 2026-12-08 and therefore does not contain this audit's changes. The Android
`build.rs` regenerates `android/libs/dosend-radio.jar` from Java source when the owner
builds an Android target; editing Java source alone does not update an installed APK.

## Identified defects and fixes

1. **Android singleton lifetime:** `NativeDiscovery::restart` assigned the result
   of `Self::start` over the old value. Rust evaluates the new value before dropping
   the old value. Java `DosendRadio.start` starts a process singleton, and the old
   `AndroidRadio::drop` calls singleton `stop`, shutting down the replacement.
   Restart now drops the old owner before creating a new one. Stop/suspend with no
   server now leaves an empty native provider instead of starting another scan.
2. **UDP recovery:** a failed initial bind on UDP 53319 left `udp = None` forever,
   while mDNS/native availability could still produce Running status. The periodic
   recovery condition now includes missing UDP and TCP providers and recreates
   only missing LAN services. Missing mDNS no longer triggers repeated BLE startup.
3. **Android BLE filter mismatch:** both advertisers emit UUID-tagged service data,
   but Android filtered a service UUID list with `setServiceUuid`. The scanner now
   filters service data with the Dosend UUID and protocol byte 1 using
   [`setServiceData`](https://developer.android.com/reference/android/bluetooth/le/ScanFilter.Builder#setServiceData(android.os.ParcelUuid,%20byte[])).
4. **Duplicate Android events:** `DosendRadio.publish` enqueued each event once in
   its conditional and once unconditionally. It now retries insertion only after
   evicting an event from a full queue. Native `E:` errors now reach the Rust log.
5. **Readiness reporting:** a pending Windows native startup is no longer counted
   as an available provider before its result is received.

These defects are verified by source inspection. They can explain silent loss of
native discovery and lack of recovery after LAN startup failure, but the exact
combination responsible for the owner's physical-device incident is not yet proven.
The existing Windows log reports BLE adapter error `0x800710DF`, so LAN discovery
must remain functional without a working Bluetooth adapter.

The Windows stored visibility flag was read without reading/outputting identity
secrets and is `true`. No app process was running during these checks. The native
stop tests do not start physical radio providers.

## Windows verification

- Controller recovery/lifetime tests: 3 passed, including a real UDP port conflict
  followed by release/recovery and pending-start cancellation.
- UDP tests: 3 passed with `cargo test --lib services::discovery::udp --
  --include-ignored --test-threads=1`. The normally ignored LAN test used real UDP
  sockets on an active local IPv4 interface: query received, response returned,
  and an Android-format response converted into a candidate. This is a local
  interface test, not cross-device broadcast or TLS reachability verification.
- `cargo check --workspace` and `cargo fmt --all -- --check` passed.
- Saved-settings network reenable regression: 1 passed (7 focused tests total).
- NSH Windows release build and setup packaging passed.
- Changed Rust modules remain below 600 physical lines; controller runner is 599.

New Windows installer output: `.nsh/out-windows-discovery-recovery/Dosend-setup.exe`.
Android must be rebuilt by the owner from this same source before the lifecycle
and BLE changes can be exercised. Physical Android/Windows mutual discovery remains
unverified; no claim is made that a successful local-socket test proves it.
