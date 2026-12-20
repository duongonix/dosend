# Dosend BLE discovery and bootstrap protocol

Dosend uses Bluetooth Low Energy for nearby discovery and small bootstrap metadata only. File data, PINs, transfer requests, and authorization never travel over BLE. A peer is usable only after its normal Dosend TLS endpoint proves the advertised UUID and certificate fingerprint.

## BLE identifiers

| Purpose | UUID |
| --- | --- |
| Dosend GATT service and advertisement service data | `5bf00001-9d5b-4e9f-aa6e-83f32f800001` |
| Read-only bootstrap characteristic | `5bf00002-9d5b-4e9f-aa6e-83f32f800001` |

The legacy service-data payload is eight bytes: advertisement version (`1`), capability flags, and a six-byte random identifier. The identifier rotates every ten minutes. Bit 0 advertises an available local-network endpoint; bit 1 advertises Wi-Fi Direct capability. The app does not expose its persistent device UUID in the advertisement.

## GATT bootstrap

The bootstrap is a UTF-8 JSON `BootstrapInfo` validated by `src/services/discovery/ble.rs`. Version 2 includes the TCP service port, persistent device UUID and display name, platform, TLS certificate fingerprint, capability flags, at most eight local endpoints, and a per-bootstrap random nonce. Native adapters currently publish at most one endpoint to keep the read compatible with legacy GATT MTUs. The protocol caps messages at 4096 bytes; the Android bridge caps its GATT value at 512 bytes.

All fields received over GATT are untrusted. Invalid versions, unknown fields, external or duplicate endpoints, control characters, zero ports, zero fingerprints, and oversized values are rejected. The receiver performs the existing pinned TLS identity probe before publishing a peer as online. Wi-Fi Direct candidates keep the `wifi_direct` connectivity method, but use the same TCP/TLS or QUIC transfer stack as other verified routes.

## Android packaging and permissions

`android/src/com/dosend/radio/` contains the small Java bridge for Android BLE and `WifiP2pManager`. `build.rs` compiles it against the installed Android SDK and writes `android/libs/dosend-radio.jar`, which NSH includes from `nsh.json`. Android 12+ runtime permissions are requested for BLE roles; Wi-Fi P2P uses `NEARBY_WIFI_DEVICES` on Android 13+ and location permission on older Android versions. On Android 6–11 that location permission is also required for BLE scanning, so denying it disables both discovery paths; Android 12+ Bluetooth permissions and Wi-Fi P2P permissions are tracked independently.

Windows uses the WinRT BLE watcher, advertisement publisher, GATT service provider/client, and Wi-Fi Direct publisher/listener. `scripts/package-windows-msix.ps1` adds the Bluetooth and Proximity device capabilities required by packaged Windows builds. Wi-Fi Direct peer association currently uses the advertised Dosend name when it matches the platform peer name, or a single-peer fallback; multiple nearby peers with different platform names can remain unresolved. All resulting IP candidates still pass through the existing pinned TLS identity probe before the registry marks them online.

Android uses BLE scanning and advertising plus a read-only GATT bootstrap, and `WifiP2pManager` peer discovery, connection negotiation, and group owner endpoint lookup. Its BLE bootstrap advertises Wi-Fi Direct only after `discoverPeers` succeeds, and withdraws that capability when P2P is disabled or discovery fails. Native P2P peer association uses the platform device name or a single-peer fallback. The bridge returns only bounded bootstrap and route events to Rust; TLS identity validation and transfer authorization remain in the shared Rust networking stack.

## Verification status

Windows `cargo check` passed, and the in-process pinned-TLS route test plus five shared BLE protocol tests passed. The full Windows library suite reported 121 passed, 2 failed, and 1 ignored; the reproducible failures are `receiver_footer_is_horizontal_and_explicit_decisions_are_observable` (layout assertion) and `negotiated_quic_transfers_and_verifies_real_file_contents` (`ConnectionLost`), and remain unresolved. Android Rust and Java sources built into an APK and launched on the API 37 AVD. The emulator showed Dosend's BLE scanner registered for the service UUID and an active advertiser; it reported Wi-Fi Direct unavailable because its P2P interface setup failed with `No such device`. No peer-to-peer transfer or physical-device interoperability was verified. The Windows MSIX package script completed and produced an unsigned package; installing a trusted package and testing Windows radio hardware are still required for physical verification.
