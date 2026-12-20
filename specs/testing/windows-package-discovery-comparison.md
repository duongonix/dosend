# Windows package discovery comparison — 2026-12-09

## Verified artifacts

Compared `.nsh/out-msix/Dosend.zip` (2026-12-07) with the payload of
`.nsh/out-windows-discovery-fixed` (2026-12-08). The owner confirms that the
former setup discovers the physical Android app and the latter setup does not.

The ZIP contains the compiled executable, app configuration and image/icon assets.
It contains no Rust source, Cargo manifest or lockfile. There is no Git repository
in this workspace from which to recover the exact old source revision. Binary
markers identify included code paths; they cannot reconstruct an exact source diff.

The comparison script `.tmp/compare-discovery-packages.cjs` reads the archive
without extraction or execution. Run with `node .tmp/compare-discovery-packages.cjs`.

| Evidence | Old ZIP | New fixed package |
| --- | --- | --- |
| Executable bytes | 40,280,576 | 40,991,232 |
| SHA-256 | `15ca3b82148d0efa7f04997de92e2b34af6c2561b725b53eb6a52dd9d2092b71` | `8a77d102f726bb1b8831d022e9f8d038cec95689432cf8ca79b6619b62fd58db` |
| `app.json` | Identical | Identical |
| Assets and file inventory | Identical | Identical |
| Inno Setup `.iss` script | Identical | Identical |
| mDNS service marker and route verifier | Present | Present |
| `dosend-win-radio` / `dosend-win-wifi-direct` workers | Absent | Present |

Only `Dosend.exe` differs among the payload files. The executable already present
beside the old ZIP is byte-identical to the executable inside it. The installed
Windows executable at `%LOCALAPPDATA%/Programs/Dosend/Dosend.exe` hashes to the
new fixed package, ruling out a stale installed binary for this observation.
The folder name `out-msix` does not confer MSIX identity on its ordinary EXE setup.

## Source findings and existing runtime evidence

Current `controller/runner.rs` starts TCP, UDP and mDNS independently of the native
radio result. `request_local_network_permission()` returns `None` on Windows, so
the Android permission gate does not intentionally stop Windows LAN discovery.
`probe.rs` adds a Wi-Fi Direct route label but retains TLS verification for LAN.

Current native discovery initializes Windows BLE and Wi-Fi Direct in a background
worker. The owner's failure on the fixed package demonstrates that moving startup
off the controller thread was insufficient to resolve this incident. Native provider
replacement/destruction can still wait on provider worker joins; this is a code risk,
not a reproduced cause of the reported failed discovery.

The existing Windows app log at `%APPDATA%/com.dosend.app/logs/app.log` records on
2026-12-09 at 12:12 UTC (20:12 Asia/Taipei):

```text
Windows BLE unavailable: ble_scan_start:The device is not ready for use. (0x800710DF)
```

This proves BLE scanning failed in that run. It does not prove why mDNS/UDP failed
to find the Android peer. Previous startup code discarded TCP, UDP and mDNS errors
with `.ok()`, leaving no corresponding LAN failure detail in that log.

## Diagnostic change and next verification

Provider startup now logs readiness at INFO and errors at WARN with a stage name
(`tcp_listener`, `udp_discovery`, `mdns`). TLS peer verification logs success at INFO
and failure categories at WARN. These messages omit peer names, UUIDs and addresses.
The change preserves discovery routing and TLS validation. It is instrumentation,
not a claimed resolution of the physical-device discovery failure.

Diagnostic installer output: `.nsh/out-windows-discovery-diagnostic/Dosend-setup.exe`.
After installing at the same location, close the old process before launching.
To include successful provider stages in the log, start from a PowerShell session:

```powershell
$env:RUST_LOG = 'info'
& "$env:LOCALAPPDATA/Programs/Dosend/Dosend.exe"
```

The next comparison must establish whether each LAN provider starts, whether any
candidate reaches TLS verification, and whether verification succeeds. Firewall
and adapter coexistence remain possible explanations, not confirmed causes.
Windows firewall reads via `Get-NetFirewallRule` returned Access denied; `netsh`
was blocked by the lean-ctx allowlist. No firewall rules were changed.

No Android emulator or device was launched or inspected. Neither application was
launched during this comparison. Windows `cargo check --workspace` passed after
adding the diagnostic messages. `cargo fmt --all -- --check` and Windows NSH
packaging also passed. Changed Rust files contain 594, 552, 206 and 34 physical
lines, all within the 600-line limit. Runtime cross-device discovery remains unresolved.
