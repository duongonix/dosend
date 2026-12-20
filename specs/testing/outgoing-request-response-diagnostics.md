# Windows request rejection before Android notification — 2026-12-09

The owner confirms mutual discovery now works. Android-to-Windows transfers work,
but the initial Windows send fails before Android displays a request. The owner
reports neither Windows running ahead of Android nor a receiver PIN requirement.
This is the metadata submission stage, before acceptance or file transport.

The existing UI mapped `InvalidRequest`, `InvalidResponse`, `PinUnsupported` and
several other categories to the same generic invalid-response message. Consequently
that displayed message alone cannot establish that the Android response was malformed.

## Change

- Preserve existing protocol validation, TTL, TLS certificate checks and PIN policy.
- Map a valid `InvalidRequest` rejection separately from a malformed response and
  give PIN incompatibility its own localized message.
- Log the failure category in the outgoing worker. Log HTTP head/body/content-type,
  ACK binding, JSON schema and explicit peer rejection failures at their source.
- JSON diagnostics contain only error classification and line/column. They do not
  dump the response body, filenames, content, PIN, request UUIDs or response tokens.

This is a diagnostic change and correction of misleading UI text, not a confirmed
fix for the owner's failed transfer. The existing Windows log had only discovery
probe failures and lacked the metadata response details needed to identify the cause.

Clock-dependent validation was inspected: an expiry more than 65 seconds in the
receiver's future produces `InvalidRequest`. No clock workaround was added because
the owner reports no skew and the actual rejection code is not yet captured.

## Verification and next step

Windows `cargo check --workspace` and formatting check passed. Both focused
response-decoding tests passed, covering explicit peer rejections and malformed
ACK/error payloads. The existing real TLS request/decision/idempotency regression
also passed (3 tests total). NSH Windows setup packaging succeeded.

Installer: `.nsh/out-windows-request-diagnostic/Dosend-setup.exe`.
After installing this Windows package, reproduce the initial Send once. Then inspect
`%APPDATA%/com.dosend.app/logs/app.log` for `Outgoing request failed`,
`Control request rejected`, `Control response failed` or `Control ... malformed`.
No Android rebuild is needed solely to capture the Windows-side rejection log.
Android runtime was not launched or inspected; physical-device resolution remains
pending the captured failure category.

## Captured reproduction

After the owner installed the diagnostic Windows package and reproduced Send,
the Windows log recorded at 2026-12-09 13:06:29 UTC:

```text
Control request rejected: error=InvalidRequest
Outgoing request failed before transfer: error=InvalidRequest
```

The peer returned a correctly framed and decodable error response, rejecting the
submission before any Android dialog appeared. This rules out malformed HTTP/JSON
for that attempt. It does not identify which receiver-side validation rejected it.
The owner reports no clock skew and no Android PIN requirement.

The owner explicitly approved a one-time exception to read Android logs over ADB.
ADB was found at `%LOCALAPPDATA%/Android/Sdk/platform-tools/adb.exe`; `devices -l`
currently lists no connected device. Android log inspection is pending USB debugging
connection/authorization. No Android emulator was launched, and no Android app was
installed or rebuilt during this investigation.

## Receiver rejection details without ADB

The owner cannot connect the phone to this PC, so ADB inspection is unavailable.
They explicitly authorized building an Android APK for manual installation only.

`TransferRequest::validate_detailed` now classifies failures using fixed codes:
`identity`, `sender_label`, `clock_future`, `item_count`, `item_metadata`,
`total_size` and `total_overflow`. Its public `validate` wrapper preserves the
original errors and validation bounds. Receiver JSON decoding failures use
`metadata_json`. No request content enters these diagnostic codes.

The receiver sends the optional `X-Dosend-Rejection` response header while retaining
the original `{"error":"invalid_request"}` JSON body and HTTP status. Existing
clients ignore the new header. The new client logs its bounded code and distinguishes
clock-related rejection and incompatible metadata in localized UI. These are
diagnostic hints only and do not authorize any transfer or bypass validation.

Both the Android receiver and Windows sender need the new packages to transmit
and interpret the detail:

- `.nsh/out-request-rejection-android/Dosend.apk` (arm64-v8a for Redmi K70)
- `.nsh/out-windows-request-rejection/Dosend-setup.exe`

Installations and the physical transfer remain owner actions. A successful APK
build is not an Android runtime verification. The exact rejected field remains
unconfirmed until the owner reproduces once with both updated packages.

The approved Android build completed successfully for arm64-v8a using NSH's default
debug signing key. No emulator/device launch or installation was performed.
Five focused Windows tests passed for detailed validation, rejection-header parsing,
malformed-response rejection and the real TLS rejection-to-sender round trip.
Windows setup packaging also completed successfully. The owner reports installing
the new Android APK; the final Windows package reproduction is pending.

## Second reproduction and complete rejection coverage

At 2026-12-09 13:27:25 UTC the new Windows log still captured
`InvalidRequest reason=unspecified`. The installed Windows binary hash matched the
new package. Offline inspection of the built APK's arm64 `libnsh.so` found all
expected diagnostic markers; this does not prove which APK the physical device
is actually running.

The first diagnostic patch omitted generic body/PIN/inbox rejection paths. Those
now provide `http_body`, `content_type`, `pin_challenge`, `pin_headers`,
`unexpected_pin`, `inbox_validation` or the generic `receiver_error` code. The base
error response adds exactly one header for every `InvalidRequest`; contextual
responses replace the generic reason rather than duplicating the header.

App version is now 1.0.1, build 2, so the installed phone version can be distinguished
from previous packages which all used version 1.0.0/build 1. Output paths:

- `.nsh/out-request-rejection-v101-android/Dosend.apk`
- `.nsh/out-request-rejection-v101-windows/Dosend-setup.exe`

No transfer bypass or expiry relaxation has been added. Resolution of the actual
rejection remains unconfirmed.

Version 1.0.1 passed Windows compilation, formatting, the complete-header unit
regression and the real TLS rejection reason test. The ARM64 Android APK build
completed successfully. Windows setup packaging is pending in this phase.
