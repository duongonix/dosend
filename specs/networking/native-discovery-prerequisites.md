# Native discovery platform prerequisites

## Status — 2026-12-07

This is a feasibility and implementation-status note. Shared Rust now defines a bounded BLE advertisement/bootstrap codec in `src/services/discovery/ble.rs`, with a rotating six-byte advertisement identifier, service UUID `5bf00001-9d5b-4e9f-aa6e-83f32f800001`, a bootstrap characteristic UUID, strict metadata/endpoint validation and MTU-aware GATT framing. Unit tests cover round-tripping, privacy rotation, malformed or oversized inputs and frame tampering.

The app still has no native BLE advertiser/scanner/GATT host or client, no Wi-Fi Direct provider, no BLE/Wi-Fi Direct permission flow, no native route lease manager, and no adapter event integration with the verified peer registry. `ConnectivityMethod` and UI labels can describe verified route types, but no Wi-Fi Direct route is currently produced. The codec alone does not make either feature available in the UI or enable a connection.

## Android

Android exposes Wi-Fi P2P through `WifiP2pManager` and broadcasted state/peer/connection changes. The documented application flow requires registering a broadcast receiver, requesting the appropriate Wi-Fi permissions, and obtaining actual `WifiP2pInfo` before using the group endpoint. Android 13+ adds `NEARBY_WIFI_DEVICES`; older target/API combinations can require location permission and Location Mode. Dosend's `nsh.json` does not yet declare or request these Wi-Fi P2P/BLE permissions, and its Rust JNI usage currently covers picker/storage operations rather than an ongoing receiver/callback lifecycle.

Android BLE APIs provide scan, advertising, GATT server and GATT client primitives. The shared service UUID, rotating identifier and bounded bootstrap framing are defined, but no Android GATT bridge consumes them yet. The native bridge must marshal callback events into bounded Rust channels, support cancellation, and stop scans/advertising when the app service stops or is suspended.

## Windows

Windows publishes WinRT Wi-Fi Direct APIs for device discovery, connection requests, connection status, and endpoint-pair retrieval. Microsoft requires the Proximity capability for Wi-Fi Direct communication ([`WiFiDirectDevice`](https://learn.microsoft.com/en-us/uwp/api/windows.devices.wifidirect.wifidirectdevice)). The owner approved MSIX packaging for this capability. `nsh.json` now declares a stable package identity and `scripts/package-windows-msix.ps1` adds `bluetooth` and `proximity` device capabilities, then repacks with MakeAppx. Windows BLE scanning and advertising are available through `BluetoothLEAdvertisementWatcher` and `BluetoothLEAdvertisementPublisher`; unpackaged desktop apps can access Bluetooth without a manifest declaration ([Bluetooth app compatibility](https://learn.microsoft.com/en-us/windows/apps/develop/devices-sensors/bluetooth-low-energy-overview)). Dosend still has no WinRT discovery bridge or resource owner for these objects. The build script produced an unsigned MSIX; installing outside Microsoft Store requires a trusted signing certificate matching `CN=DuongOnix`.

## Interoperability boundary

Public APIs establish that platform primitives exist; this does not prove Windows↔Android interoperability. Real integration must first verify adapter support, system consent, Group Owner negotiation, assigned IP endpoints, coexistence with the user's current Wi-Fi, firewall reachability, and cleanup on both physical platforms. A successful Wi-Fi Direct group must still pass Dosend's TLS identity verification before a peer is marked Online. BLE advertisements and GATT data remain untrusted bootstrap input.

Windows shared-code tests were run for the BLE codec; no native BLE or Wi-Fi Direct device test, emulator test, or physical Windows/Android interoperability test has been run. The repository rule limits agent verification to Windows and prohibits emulator/device inspection, so Android runtime behavior and cross-device interoperability remain unverified. See [transport negotiation](transport-negotiation.md) for the implemented QUIC and TCP/TLS portion.

## Platform references

- [Android Wi-Fi P2P overview](https://developer.android.com/develop/connectivity/wifi/wifip2p)
- [Android Wi-Fi Direct APIs and permissions](https://developer.android.com/develop/connectivity/wifi/wifi-direct)
- [Android BLE overview](https://developer.android.com/develop/connectivity/bluetooth/ble/ble-overview)
- [Windows Wi-Fi Direct APIs](https://learn.microsoft.com/en-us/uwp/api/windows.devices.wifidirect)
- [Windows BLE advertisements](https://learn.microsoft.com/en-us/windows/apps/develop/devices-sensors/ble-beacon)
