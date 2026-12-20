# Windows desktop → Android Emulator development route

## Cause and implementation

The owner's emulator advertises an internal NAT endpoint such as 10.0.2.16:53318. Android can connect out to Windows, while Windows cannot initiate a connection to that internal endpoint without an emulator TCP redirection. Discovery of a name does not prove reachability.

Debug builds support an explicit process-local DOSEND_DEV_ROUTES value:

```text
<peer-uuid>=127.0.0.1:53328
```

Use semicolons for multiple mappings (at most eight, 1024 bytes total). Each mapping requires a non-nil peer UUID and a literal loopback endpoint with a nonzero port. Duplicate UUIDs, hostnames, non-loopback destinations and malformed/oversized configuration invalidate the entire mapping; discovery then uses the original addresses. Restart the desktop process after changing the variable.

Only a matching real mDNS candidate gets the loopback route prepended. The normal probe verifies its advertised certificate fingerprint, TLS proof of possession, UUID and protocol. On success the registry stores that checked address, and the existing metadata-request client uses it with the same TLS pin. This does not pair or trust the peer, create fixture peers, force Online, or send requests automatically. A UUID/pin mismatch fails verification. Connection refusal/timeout can fall back to advertised addresses.

The development configuration is compiled out when debug assertions are disabled, including normal release builds. It neither changes manual connection's local-network address policy nor adds ADB/network dependencies to the application. The registry also preserves a verified secondary endpoint across repeated advertisements if that endpoint remains in the candidate's address list.

## Current protocol update

Receiver Accept/Cancel and reciprocal discovery introduction require the current source on both peers. Rebuild/reinstall Android before checking these features: the previous APK can show Windows→Android Online through this dev route but cannot introduce Windows back or return the new v2 decisions. See [current Windows-only verification](../testing/request-decisions.md).

## Owner workflow

Keep the existing Android Dosend app running and visible. Close the old Windows Dosend instance before starting a new development session. In the repository's PowerShell terminal run:

```powershell
.\scripts\dev-windows-emulator.ps1 -PeerId '<Android-Dosend-UUID>'
```

Use the UUID of the intended Android installation, not its name or IP. The current installation UUID was observed during the prior authorized emulator task; reinstalling after deleting app data can change it. The script defaults to emulator-5554, selects a free loopback host port automatically and uses Android listener port 53318. Override -EmulatorSerial, -DevicePort, -HostPort or -AdbPath when necessary. Use the port actually advertised by Android if its preferred listener port was occupied.

The script invokes the installed adb.exe emulator-console command to add a loopback host-to-emulator TCP route, sets DOSEND_DEV_ROUTES only in its own process, and runs the Windows debug app. Transport negotiation accepts the verified emulator's advertised device port behind this loopback alias, but automatic mode uses TCP/TLS because the script does not forward UDP/QUIC. It does not launch or inspect an emulator, install an APK, alter firewall settings or modify persistent environment variables. Only the Windows app needs rebuilding for this route support.

Keep the terminal/session open while testing. Its finally block removes only the redirection it successfully created and restores the previous environment when the runner exits. An occupied route is reported and left untouched. If the terminal is forcibly terminated, use the host port printed by the script to remove this session's route:

```powershell
& "$env:LOCALAPPDATA\Android\Sdk\platform-tools\adb.exe" -s emulator-5554 emu redir del tcp:<host-port-printed-by-script>
```

With working mDNS discovery and the forward running, Windows can verify Android and show Online. Accepting a request then streams real file bytes over the same pinned TLS route; received files are saved in the Android app's Dosend storage folder. Closing/backgrounding the Android app may withdraw its advertisement; the development route does not bypass visibility or lifecycle policy.

This is a local emulator development workflow. Physical devices use reachable LAN endpoints. It does not implement general NAT traversal. Android reverse requests to Windows can still be blocked by Windows Firewall; this workflow deliberately adds no firewall exception.

## Verification scope

The Windows loopback TLS integration test sends six real binary files after explicit acceptance, checks BLAKE3 verification and reads each finalized destination file. A registry regression test rejects upload authorization before acceptance. The launcher was not executed against an emulator.

The follow-up obeys the newest AGENTS.md: Windows verification only; no Android emulator/device was launched or inspected. Android runtime receipt and physical-device LAN connectivity remain for the owner to verify. Previous emulator observations are recorded separately in [device-discovery verification](../testing/device-discovery.md).
