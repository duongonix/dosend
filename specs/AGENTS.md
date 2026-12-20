# AGENTS.md — Dosend

## 1. Purpose and authority

This file defines mandatory engineering rules for all coding agents working on Dosend. Read it before modifying the repository. Inspect the current implementation, relevant specifications, and nested AGENTS.md files before starting. Follow explicit user requirements and preserve approved product decisions. Do not silently change the technology stack, protocol, branding, or supported platforms. Report conflicts and material limitations.

## 2. Product definition

Dosend is a lightweight, native, cross-platform application for secure, high-speed file sharing between devices. Develop it to run on macOS, Windows 10/11, Linux, Android and iOS. Agent verification is limited to Windows; the owner verifies the other operating systems.

The initial product is local-network-first: Wi-Fi, Ethernet and hotspot connections, without mandatory Internet access, accounts, cloud storage or a central server. Each device may act as sender and receiver. Support files, multiple files, folders and text through incremental implementation. Discovery, transfer progress, cancellation, history, pairing and trusted devices are product goals, not claims of existing functionality. Resume, background transfer and additional transports must be implemented only within the approved task scope.

## 3. Mandatory technology stack

- Use Rust for application logic and Native Shell (NSH) Rust APIs for UI.
- Do not introduce TSX, React, JavaScript UI, HTML/CSS UI, WebView, Electron, Tauri, Flutter or GPUI as substitutes.
- Native platform bindings for Android, iOS, Windows, macOS or Linux are permitted only as narrowly scoped bridges where necessary; keep shared logic in Rust.
- Preserve working NSH project configuration and the existing toolchain. Use Cargo Workspace when justified by real module boundaries.
- Develop the app for macOS, Windows, Linux, Android and iOS from the beginning. Keep shared Rust and NSH code portable and put native differences behind platform adapters. Do not assume desktop-only APIs work on mobile.

## 4. Native Shell research requirements

Official references:

- https://nsh.dev/docs/
- https://github.com/longbridge/nsh

Before implementing an NSH feature, identify the installed framework and CLI versions, inspect official documentation, version-matched Rust examples, dependency source and relevant platform backends. Prefer local source and Cargo registry source when network access is unavailable. If necessary, obtain a version-matched source checkout outside the product workspace.

Never invent components, methods, properties, events, CLI flags or platform capabilities. Do not translate React or CSS APIs into fictional Rust APIs. Verify layout, state, image/SVG rendering, gradients, scrolling, dialogs, input, safe areas and lifecycle behavior against actual APIs. Prefer existing NSH components. Implement custom components or Canvas only when needed. If a feature is unsupported, investigate native-compatible alternatives and document the limitation. Do not conceal it behind a WebView or fake implementation.

## 5. Repository architecture and module limits

Inspect existing structure before restructuring. Prefer clear boundaries between:

- Application shell, navigation, state and commands.
- Shared UI components and theme tokens.
- Desktop and mobile composition.
- Domain models and transfer lifecycle.
- Discovery, protocol, transport and security.
- Storage, history and settings.
- Platform adapters and permissions.
- Tests, fixtures and technical documentation.

Use focused Rust modules or workspace crates when appropriate. Domain and networking code must not depend on UI rendering. Platform-specific code must remain behind explicit interfaces and conditional compilation. Avoid circular dependencies, global mutable state, unnecessary abstraction and duplicated logic.

**Hard limit: no maintained source-code file may exceed 600 physical lines, including comments and blank lines.** Prefer 100–300 lines where practical. Automatically split growing modules before reaching the limit. Do not ask permission for routine module extraction. Do not evade the limit through minification, giant macros or moving unrelated logic into arbitrary files. Generated and vendored files are exempt; do not hand-edit them. Check changed source files before completion. Document any pre-existing violations and avoid expanding them.

Create directories and modules as needed; do not create speculative empty crates. Preserve public interfaces unless a change is justified and documented.

## 6. Dependency policy

Prefer mature, maintained, efficient libraries over unnecessary custom implementations. Evaluate compatibility with the pinned Rust/NSH versions, macOS, Windows, Linux, Android and iOS targets, license, security history, dependency footprint, binary size and runtime cost. Add dependencies only when used. Avoid multiple libraries for the same responsibility. Keep Cargo.lock reproducible and do not perform unrelated dependency upgrades.

Candidate libraries, subject to verification and actual need:

| Area | Candidates |
| --- | --- |
| Async I/O | tokio, tokio-util |
| HTTP | axum, reqwest |
| Discovery | mdns-sd, socket2 |
| TLS | rustls, rcgen |
| Integrity | blake3 |
| Buffers | bytes |
| Serialization | serde, serde_json |
| Identifiers | uuid |
| QR generation | qrcode |
| Diagnostics | tracing |
| Platform integration | windows, jni |

These are candidates, not mandatory dependencies. Use a reviewed TLS implementation; never implement custom cryptography. Document significant dependency decisions in specs/.

## 7. Visual identity and UI fidelity

Dosend uses the approved Colorful Bento design: a near-black canvas, white typography, generous rounded cards, and solid lime, pink, lavender, orange and electric-blue accents. Favor clean surfaces without decorative borders, shadows or gradients. The logo combines a paper airplane and lightning bolt inside a rounded square. Use the supplied logo, not a generic Send icon.

Locate and inspect approved reference images in specs/images/ or other existing reference directories. Reference images override provisional measurements and colors unless the user explicitly requests a change. The 2026-12-05 Colorful Bento redesign request supersedes older visual references and historical theme notes. Do not invent missing reference details or claim to have inspected unavailable images. Document assumptions.

Before building a screen, analyze composition, dimensions, alignment, padding, gaps, typography, icons, border thickness, radii, shadows, gradients and visual hierarchy. Implement actual interactive components, never a screenshot as the UI background. Avoid generic dashboard templates, excessive glow, unnecessary blur, oversized text and inconsistent spacing.

Centralize theme tokens for colors, typography, spacing, radii, borders, shadows and interaction states. Reuse a consistent outline icon family such as compatible Lucide SVG assets. Verify rendering support; do not use emoji as production icons. Preserve logo aspect ratio and cache decoded assets.

Use shared components for buttons, navigation, device cards, transfer rows, progress bars, dialogs, settings, status indicators and feedback. Include hover, pressed, focus, disabled, selected, loading and error states as applicable. Maintain readable contrast and accessible labels. Do not make controls appear functional when they are not.

## 8. Platform-specific UI

### Windows

Use a responsive desktop layout with a custom top bar and horizontal navigation tabs below it, without a sidebar. Support resizing, high-DPI scaling, keyboard navigation, mouse interactions and independently scrollable content. Use actual native window controls; never draw nonfunctional close/minimize/maximize buttons. Preserve the approved action cards, device lists and transfer sections. Avoid horizontal overflow and clipping at smaller window sizes.

### Android and iOS

Use dedicated mobile composition, not a scaled-down desktop interface. Respect status/navigation bars, display cutouts, keyboard insets, density and lifecycle. Provide touch targets of at least 48 dp where practical. Use the approved Colorful Bento cards and floating capsule navigation. Support touch scrolling, system Back behavior and permission-denied states. Do not rely on hover. Keep storage-provider and permission behavior behind platform adapters.

### macOS and Linux

Use the shared responsive desktop composition and native NSH integrations. Keep file pickers, window behavior, and system APIs portable or isolated behind platform adapters; do not let Windows-specific assumptions leak into shared UI or domain logic.

### Shared behavior

Share domain models, commands, state, theme tokens, formatting and reusable components. Keep platform differences isolated. Handle long filenames, device names, empty lists, offline states, errors and varying viewport sizes gracefully. Externalize user-facing strings to facilitate localization; do not impose an unapproved language policy.

## 9. State and interaction architecture

Use the actual NSH Rust reactive APIs. Keep state typed and predictable. Separate UI state from domain state. Model transfer lifecycle explicitly, for example queued, awaiting approval, transferring, paused (when supported), completed, cancelled and failed. Validate transitions and prevent stale asynchronous updates from overwriting newer state.

Use stable device and transfer identifiers. Keep progress monotonic within a transfer attempt. Distinguish estimated speed/remaining time from measured values. Throttle/coalesce frequent progress events rather than rebuilding the UI for every network chunk. Avoid polling when event-driven updates are possible.

Fixtures must live in isolated test/demo modules. Never present mock discovery, fake transfer progress, fake QR codes or simulated completion as production behavior. Unsupported controls must be disabled, omitted or explicitly marked as prototype functionality.

## 10. Network and discovery architecture

Use a shared Rust networking core with platform adapters. Prefer asynchronous, event-driven I/O. LAN discovery may use mDNS and/or UDP multicast with a manual address/pairing fallback. Discovery is not authentication. Treat all advertisements as untrusted, deduplicate devices, expire stale entries, handle multiple interfaces and network changes, and bound discovery traffic.

Use a versioned, documented transfer protocol. Prefer HTTPS streaming with authenticated TLS for initial implementation; any alternative transport requires a documented decision. Define request/response schemas, identifiers, capability negotiation, error codes, timeouts, cancellation and compatibility behavior. Do not introduce a central service or Internet dependency without approval.

Do not assume all devices on the same Wi-Fi can communicate: handle client isolation, firewalls, multicast restrictions, VPNs and address changes. Avoid automatically opening broad firewall rules or exposing services to the public Internet.

## 11. High-performance file transfer

Stream files directly between storage and network using bounded reusable buffers. Never load an entire large file into RAM. Use 64-bit file sizes and offsets. Apply backpressure, bounded queues, bounded concurrency and cancellation. Choose buffer sizes through measurement rather than arbitrary claims. Avoid redundant copies, unnecessary serialization and per-chunk UI updates.

Support large files and multiple-file batches without memory usage scaling linearly with total payload size. Preserve directory structure safely. Handle empty files, Unicode filenames, inaccessible files, storage exhaustion, interrupted connections and source files modified during transfer.

Write incoming data to safe temporary files and publish final files only after required size and integrity validation. Use atomic rename where supported; account for Android content providers and filesystem differences. Never report completion before successful finalization. Clean up partial data according to explicit cancellation/resume policy.

Implement resume only with validated offsets, transfer identity, source consistency and integrity checks. Do not blindly append to existing files. Use configurable concurrency and sensible timeouts. Avoid compression of already-compressed media unless benchmarks justify it.

## 12. Security and privacy — non-negotiable

- Authenticate peers using an explicit pairing/trust mechanism, such as verified certificate fingerprints or authenticated pairing codes. Encryption without peer authentication is insufficient.
- Never disable TLS certificate verification as a production workaround. Protect private keys and trust records using platform-appropriate secure storage.
- Require explicit receiver approval by default. Any trusted-device auto-accept behavior must be opt-in and clearly scoped.
- Treat filenames, paths, metadata, sizes, identifiers and network payloads as hostile input.
- Reject absolute paths, traversal segments, unsafe symlink/reparse-point escapes, reserved filenames and destination paths outside the approved root. Prevent races where practical using safe filesystem primitives.
- Never silently overwrite existing files. Use a safe collision policy and explicit approval for replacement.
- Bound metadata size, file counts, connection counts, request rates, allocations and timeouts. Validate declared sizes against actual bytes and available storage.
- Verify integrity with a suitable hash such as BLAKE3 where required. A checksum is not a substitute for authentication.
- Never automatically execute or open received files.
- Do not collect telemetry, upload files, expose secrets or send user data to external services without explicit approval.
- Redact secrets and sensitive paths from logs. Never commit private keys, tokens, signing credentials or personal files.

Security checks must be enforced in the core, not only in UI controls. Add regression tests for malformed requests, unauthorized transfers, path traversal and cancellation.

## 13. Platform integration

Windows: use supported native file pickers, filesystem APIs, firewall behavior, notifications and tray integration when required. Avoid requiring administrator privileges for normal use. Do not alter system settings without consent.

macOS and Linux: use supported native file pickers and desktop APIs through NSH or narrow platform adapters. Keep permissions, notification, and window behavior appropriate to each OS.

Android: use Storage Access Framework/content URIs and scoped storage as appropriate. Do not assume content URIs are normal filesystem paths. Request only necessary permissions, handle denial/revocation, and respect target SDK restrictions. Implement background transfer using the appropriate supported foreground-service mechanism when required, including notifications and lifecycle handling. Evaluate multicast locks and network permissions; release resources promptly.

iOS: use the supported NSH/iOS storage and permission APIs through narrow platform adapters. Respect sandboxed document access, share-sheet behavior, app lifecycle and background-execution limits. Do not reuse Android-specific storage assumptions.

Do not modify global environment variables, reinstall SDKs or change signing configuration unless a real blocker requires it. Document platform-specific prerequisites and limitations.

## 14. UI and runtime performance

Target smooth 60 FPS UI interactions on representative hardware; this is a target, not a verified benchmark. Never perform blocking network, filesystem, hashing or heavy computation on the UI thread. Use bounded background work and appropriate async or blocking-worker facilities. Do not hold locks across await points unnecessarily.

Minimize redraws, allocations, image decoding, layout recalculations and unnecessary state propagation. Virtualize long lists when supported and useful. Avoid expensive continuous animation and idle polling. Stop unused tasks and release sockets, buffers and platform resources on shutdown or lifecycle changes.

Measure release builds for throughput, CPU, memory, UI responsiveness and idle behavior. Record device, network, file size, build configuration and test conditions. Do not promise maximum link speed or fixed RAM usage without evidence.

## 15. Rust quality standards

Use idiomatic Rust, clear naming, typed errors and explicit ownership. Prefer safe Rust. Avoid unwrap/expect/panic in recoverable production paths. Handle errors with context and user-friendly messages. Avoid unnecessary cloning, unbounded channels and detached tasks. Document any unsafe code with its safety invariants and minimize its scope. Use comments to explain non-obvious decisions, not repeat code.

Keep formatting consistent with rustfmt. Resolve relevant Clippy warnings rather than broadly suppressing them. Do not remove tests, weaken validation or hide failures to obtain a successful build.

## 16. Testing and verification

### Owner-directed cross-platform verification scope

- Develop for macOS, Windows, Linux, Android and iOS, but verify UI and runtime behavior on Windows only during agent work.
- The user verifies runtime behavior on macOS, Linux, Android and iOS. Do not launch or inspect an Android emulator/device unless the user explicitly changes this rule.
- Keep non-Windows implementation in scope and clearly label its runtime behavior as unverified unless the user has verified it.

Run applicable checks using the actual project structure and toolchain:

```sh
cargo fmt --all -- --check
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets
```

Adapt commands for platform-gated crates and documented NSH CLI syntax. Verify execution and UI behavior on Windows only. Do not build or run other operating-system targets for verification unless the user explicitly changes this rule; do not claim a non-Windows platform passed if it was not tested.

Test unit-level domain logic, protocol compatibility, malformed inputs, path validation, transfer state transitions, cancellation, interrupted transfers, storage failures, Unicode names and large-file streaming. Keep automated checks runnable on Windows; cross-operating-system runtime and transfer checks belong to the user. Test concurrency, network changes and resource cleanup with safe fixtures. Avoid using real personal files as fixtures.

For UI changes, run the application, capture actual screenshots, compare with approved references, and correct visual discrepancies. Check resizing, DPI, safe areas, scrolling, navigation, focus, touch targets, dialogs, long text and empty/error states. Store relevant screenshots under specs/ui/screenshots/. Compilation alone is not visual verification. Report unavailable devices, screenshot tools or other blockers.

## 17. Documentation is mandatory

After every implementation or setup task, create or update relevant documentation under specs/. Documentation must reflect actual implementation, not merely planned features.

Suggested documents (adapt to existing structure):

- specs/architecture.md — boundaries, data flow and platform adapters.
- specs/technology.md — dependencies, versions and decisions.
- specs/protocol.md — wire format, compatibility and error semantics.
- specs/discovery.md — discovery and fallback behavior.
- specs/transfer-engine.md — streaming, state, concurrency and cancellation.
- specs/security.md — trust model, threat mitigations and storage safety.
- specs/platform/windows.md and android.md — platform integration and prerequisites.
- specs/ui/design-system.md — theme tokens and components.
- specs/ui/windows.md and android.md — layouts and interactions.
- specs/ui/reference-analysis.md — reference measurements and assumptions.
- specs/ui/verification.md — screenshots, differences and limitations.
- specs/performance.md — methodology and measured results.
- specs/testing.md — commands, test cases and results.
- specs/progress.md — completed work, blockers and next steps.

Update only relevant documents; do not generate redundant boilerplate. Record new commands, dependencies, public interfaces, migrations, tests and known limitations. Clearly distinguish implemented, verified, planned and blocked work. Never fabricate benchmarks or test results.

## 18. Agent workflow

1. Read instructions and inspect repository state, existing changes and relevant specs.
2. Identify the requested scope, platform impact and acceptance criteria.
3. Verify framework APIs and dependencies before implementation.
4. Make the smallest coherent change that satisfies the task, while maintaining modularity.
5. Implement real behavior or explicitly isolated prototype behavior as requested.
6. Add or update tests and verify source-file line limits.
7. Run applicable build, lint, test and visual checks on Windows only.
8. Fix regressions and compare Windows screenshots when available; leave other operating systems for owner verification.
9. Update specs/ and progress documentation.
10. Report results, changed modules, tests, limitations and remaining work.

Do not stop at a plan when implementation is requested. Do not silently expand scope, discard unrelated user changes, run destructive Git commands, publish releases, push commits or modify production services without authorization. Ask for clarification only when a material decision cannot safely be inferred. Make routine implementation decisions independently and document them.

## 19. Definition of done

A task is complete only when its requested behavior is implemented, architecture remains maintainable, relevant checks have passed or blockers are explicitly reported, and documentation is current. UI changes must match the approved design as closely as verified platform capabilities allow. Security and data integrity must not be sacrificed for convenience or visual fidelity. No new maintained source file may exceed 600 lines. Never describe untested, mocked or incomplete functionality as finished.

**Dosend engineering priorities:** data safety and security, correctness, native visual quality, responsiveness, transfer performance, cross-platform consistency, maintainability and low resource consumption.
