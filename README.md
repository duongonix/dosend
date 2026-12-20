# Dosend

Dosend is a native Rust file-sharing app built with Native Shell. Develop it for macOS, Windows, Linux, Android and iOS, with shared Rust state and platform-appropriate desktop/mobile layouts. Agent verification is Windows-only; the owner verifies the other operating systems.

## Run on Windows

```sh
nsh run --target windows
```

The development window opens at 800 × 800. Windows uses Dosend's custom top bar with native window controls.

Windows packages are written to `.nsh/out/windows` with `nsh package --target windows --out .nsh/out/windows`. Use a corresponding stable folder under `.nsh/out` for each other target OS, replacing the previous build for that OS.

## Verification scope

The development verification target is Windows only. macOS, Linux, Android and iOS runtime checks are performed by the owner.

The app uses native file pickers, local discovery, an authenticated QR connection handoff, incoming approval and a real transfer engine. Connect opens the QR scanner on mobile or allows image selection on every platform; the desktop camera action is unavailable in the pinned NSH version. Runtime verification outside Windows belongs to the owner.

See `specs/architecture.md` and `specs/ui/` for design measurements, platform layouts, component responsibilities, and verification notes.
