# Device discovery verification

## Unified registry and route-selection tests (2026-12-07)

Automated registry coverage verifies that equal UUID/fingerprint observations from two providers produce one row with two verified routes; removing one provider preserves the other route; identity fingerprint conflicts disable all routes; identical names under distinct UUIDs stay separate; and unverified advertisements are not selectable. The route selector ranks valid nonzero-port candidates, deduplicates endpoints and skips failed candidates. The higher-level fault-injection transfer test is documented in [transfer performance checks](transfer-performance.md).

## Windows offline status for Android Emulator (2026-12-05)

The emulator advertises a guest NAT address such as `10.0.2.15:53318`. Windows can receive the mDNS advertisement but cannot initiate TCP to that guest-only address, so the verified TLS probe correctly marks the device unreachable/offline. This is a route limitation, not proof that Android Dosend is stopped. The debug Windows launcher adds an ADB emulator-console TCP redirection and substitutes a UUID-scoped loopback candidate; the standard TLS fingerprint and device UUID checks still decide Online. See [the launcher workflow](../platform/windows-emulator-development.md).

The launcher and transfer route have not been run against an emulator in this follow-up. Current AGENTS.md permits Windows verification only; Android runtime and physical Android connectivity remain owner verification.

## Automatic discovery follow-up (2026-12-05)

- The discovery controller automatically restarts the mDNS browse every 15 seconds while active, and retries mDNS/server startup after failures. An unexpected stopped browse triggers recovery without the manual Refresh control.
- Existing TLS-verified probes recheck known peers every 20 seconds; observations expire after 30 seconds. Android foreground/background multicast-lock lifecycle remains unchanged.
- `cargo check --workspace`, `cargo fmt --all -- --check`, `cargo test --workspace` (66 passed, 1 ignored), strict all-targets Clippy, and Windows packaging passed. Windows UI recheck was stopped when the tool detected direct user input; Android runtime was not checked per the platform rule.
- This change does not verify peer interoperability or continuous background behavior.

**Date:** 2026-12-02 (Asia/Taipei)  
**Status:** Builds passed; mutual Windows/Android discovery not verified

## Environment

- Windows host running NSH 0.7.2.
- Android Emulator `emulator-5554`, API 37, x86_64 (`Medium_Phone_API_37.0`).
- Android API 37 local-network permission was granted to `com.dosend.app` during the run.
- No physical Android device was tested. Emulator results do not establish physical-device interoperability.

## Build and test commands

| Command | Result |
|---|---|
| `cargo fmt --all` | Passed |
| `cargo check` | Passed on Windows target |
| `cargo test --lib` | Passed: 32 tests, 0 failures |
| `nsh run --target windows` | Windows runner built and launched |
| `nsh package --target android --abi x86_64 --run --device emulator-5554` | Android Rust library linked, APK packaged, installed and launched |
| `cargo test` | Failed before running all targets: `examples/support/send_confirmation.rs:107` assigns an integer to UUID `Device.id` while compiling `send_confirmation_preview` |

The example compile failure is outside the discovery modules and was left unchanged. The discovery library test suite is green.

## Runtime observations

- Windows opened TCP 53318 on active local interfaces and had UDP 5353 open while Dosend was running.
- In one paired run, the Windows device list showed an Android emulator DNS-SD advertisement at the emulator NAT endpoint `10.0.2.15:53318`, but the peer status was Offline. This proves one mDNS observation only; the identity endpoint was not verified through that address.
- In a later run with both applications open, Windows and Android each showed `Nearby devices (0)`. Android did not show the Windows host. The result was not stable and does not prove mutual discovery.
- The Android app showed its local endpoint as Online. `WifiManager.MulticastLock` appeared in `dumpsys wifi` while the app was foreground, disappeared after sending the app to the background, and reappeared when the app returned to the foreground.
- A TCP connection from the emulator to the Windows listener succeeded, but this did not make Windows mDNS advertisements appear in the Android registry.
- No transfer was attempted; all existing transfer progress remains simulated.

## Current limits

- Physical Windows↔Android verification on the same Wi-Fi is still required. Do not claim cross-platform discovery success from these emulator observations.
- DNS-SD resolution currently accepts IPv4 candidates only. Scoped IPv6 literals are supported only by manual probing.
- Android uses raw `mdns-sd`; no `NsdManager` adapter is present. The multicast lock is lifecycle-scoped, but the service's physical-device behavior remains unverified.
- No UDP fallback, QR pairing, authenticated trust establishment, or real file transfer is implemented.
- Default `cargo test` needs the send-confirmation preview example updated for UUID-based device IDs; that file was not changed as part of discovery work.
