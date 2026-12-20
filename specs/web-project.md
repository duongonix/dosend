# Dosend web project

## Scope

`dosend-web/` is a standalone SvelteKit website for Dosend. The marketing landing page remains at `/` and the browser application lives under `/app/`. Source and build output remain separate from the Rust and Native Shell application at the repository root.

The browser app now registers with the existing Dosend Worker, manages Internet friends and presence, and sends files directly between compatible Dosend Web browsers using WebRTC DataChannels. A standalone native peer adapter now negotiates the matching DataChannel with the existing registered device certificate. Worker version 3 request routing and the bridge into native approval/storage are still pending, so the adapter is not advertised and native transfers remain on the existing version 2 ICE/QUIC and TCP/TLS paths.

## Design and content

- The landing page follows the supplied Dosend image with a near-black canvas, desktop and phone app mockups, and lime, lavender, pink, and orange bento cards.
- The hero contains platform marks plus repository and download actions. Sections cover product benefits, sharing tasks, platform availability, privacy, FAQs, support and footer navigation.
- The responsive layout includes a skip link, semantic headings, native disclosure controls, visible focus styles and reduced-motion handling.
- The logo is based on `specs/images/logo.png`. The social preview is `dosend-web/static/images/dosend-social-card.png`.
- The `/app/` routes are Home, Transfers, History, Devices and Settings. Desktop uses horizontal navigation tabs. Mobile uses the floating navigation capsule and Home shortcuts.
- The browser app keeps its Colorful Bento styling, English and Vietnamese localization, and local promotional carousel. Carousel motion pauses when the document is hidden, animations are disabled or reduced motion is requested.
- Browser-only actions use browser APIs. Unsupported native discovery, QR pairing, sockets, filesystems, PIN, startup and operating-system controls are omitted or explained.

## Stack and build

- SvelteKit, Svelte 5 and TypeScript.
- Tailwind CSS 4 through its Vite plugin, Lucide Svelte interface icons and Font Awesome brand marks.
- `@sveltejs/adapter-static` writes prerendered files to `dosend-web/build/`.
- `@noble/hashes` provides incremental BLAKE3 hashing for received and sent file bytes.
- App routes hydrate for browser interactions. The marketing route is prerendered.
- A versioned service worker caches the static app shell only. It excludes Worker signaling, authentication and transfer payloads.

## Product facts and compatibility

- Windows and Android are marked as local builds because artifacts exist in `.nsh/out/windows/` and `.nsh/out/android/`. Public release links are not configured.
- iOS, macOS and Linux have no public packages configured. The SvelteKit site is separate from the native application. The NSH WebAssembly app target has been removed.
- The native app uses authenticated TLS 1.3, pinned device certificates, receiver approval, optional six-digit challenge proof, and BLAKE3 integrity checking before a received file is published.
- The existing Worker provides identity, friendship, presence and signaling. File contents and transfer progress are not sent through it.
- Native direct transfers use an ICE-nominated UDP socket with Quinn QUIC or the existing TCP/TLS path. Version 3 WebRTC DataChannel signaling is currently limited to browser peers that advertise `webrtc-datachannel-v1`.
- The native peer adapter is in `src/services/discovery/webrtc.rs`. It validates bounded SDP, binds the DTLS fingerprint to the registered native certificate and negotiates the `dosend-transfer-v1` / `dosend-web-v1` channel. It is currently a peer-transport module and is not connected to native transfer UI or Worker version 3 signaling.
- The web app does not offer native peers as file-transfer recipients until native approval, transfer streaming and safe storage are bridged to this DataChannel. The existing native v2 flow remains active.
- Browser WebRTC connectivity uses STUN only. No TURN relay is configured. Some NAT and firewall combinations may block direct peer connections.
- Web transfers require both peers to be online. Receiving requires a secure context and browser support for the File System Access directory picker.

## Browser identity, signaling and storage

- A non-extractable P-256 signing key and persistent browser UUID are used for registration and signed Worker API requests.
- A WebRTC certificate fingerprint is bound to the registered browser identity and checked against the SDP fingerprint.
- The browser obtains a short-lived, single-use ticket for WebSocket authentication. Long-lived session tokens are not put in WebSocket URLs.
- Local storage holds language, animation, device name and history preferences. IndexedDB holds browser identity material and up to 1,000 metadata-only history rows.
- Selected `File` objects remain in memory in the current tab. Data is streamed directly over the peer connection and is not stored in Worker or IndexedDB.
- Receivers choose the save directory before acceptance. Paths are checked against traversal and reserved names, collisions receive a unique filename, and files are hash-verified before the writer is closed.
- The service worker does not cache signaling requests or private file data.

## Local workflow

Use Node.js 24.19.0 and npm 11.17.0 from `dosend-web/`.

```powershell
npm install
npm run dev
npm run check
npm run build
npm run preview
```

Local development defaults to the Worker on `http://127.0.0.1:8787`. Run the Worker locally with `DOSEND_WEB_ORIGINS=http://localhost:5173` configured for Wrangler. Do not use `--remote` for local verification. Set `VITE_DOSEND_SIGNALING_URL=http://127.0.0.1:8787` only when changing the local endpoint.

The landing-page components live in `src/lib/components/`. App UI, browser capability detection, identity, signaling, WebRTC transfer, persistence, state and translations live in `src/lib/app/`. Keep maintained source files at or below 600 lines.

## Verification and limitations

- Windows `npm run check` passed with zero errors and warnings.
- Windows `npm run build` wrote static output to `build/`.
- Cloudflare Worker `node --check src/index.mjs` passed and Worker unit tests passed 29/29, including version 2 ICE compatibility and version 3 capability gating.
- No real two-browser file transfer was run. Web-to-native and native-to-Web remain unsupported until the native adapter is connected to Worker v3 signaling, approval and file storage.
- No production API request or deployment was performed. STUN gathering was not run as part of verification.
- Non-Windows browsers and runtime behavior on macOS, Linux, Android and iOS remain unverified.
- Prior native visual inspection created a Dosend process and exposed existing local History in an inadequately isolated WebView2 profile. The app was closed, no history content was copied into the web project and temporary profiles were removed after confirming no Dosend process remained.

The native app remains independent. Build and run supported native targets through the Native Shell workflow in the root project instructions.
