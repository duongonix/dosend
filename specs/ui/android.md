# Android UI

- The Android root uses the same shared application state, colors, icons, and dialog components as Windows. Production nearby-device rows come from live discovery; an empty result stays empty.
- On Home, the 56 px top bar shows the Dosend icon and wordmark. Other pages retain live discovery status and the More/settings action.
- Home places lime Send and pink Receive cards in a two-column row, followed by four accent shortcuts for Devices, QR, History, and Settings, then the permanent orange network and electric-blue promotion banners. Active and recent transfer previews remain on their own pages.
- Home / Transfers / Settings is anchored in a fixed floating capsule at the bottom. Devices, QR, History, and Settings remain one-tap Home shortcuts.
- Content is vertically scrollable and the root uses NSH's `p_safe_area()` to keep controls clear of system insets.
- History, Devices, and Settings use the same centered 700 logical px maximum shared container, which fills narrower phone and tablet viewports.
- The Devices toolbar keeps Add Device and Refresh adjacent at the right; the refresh SVG is shared with desktop. Icon-only buttons retain localized accessibility labels.
- The header logo and Android launcher icon use the production copy of `specs/images/logo.png` at `assets/brand/dosend-icon.png`, selected by the existing `nsh.json` `icon` entry. NSH's Android packager consumes that square PNG for launcher resources. Runtime verification of this update remains with the owner.
- Dialog width is constrained for phone layouts. Buttons use at least 32–48 px bounds depending on the control; transfer actions are separated from progress text.
- Android discovery targets API 37 and declares `ACCESS_LOCAL_NETWORK` and `CHANGE_WIFI_MULTICAST_STATE`. NSH asks for local-network permission before starting mDNS. Raw DNS-SD discovery holds a multicast lock while foreground discovery is active, releases it in the background and reacquires it on resume.
- The 2026-12-05 redesign build and emulator verification results are recorded in `specs/progress.md`; platform runtime is otherwise subject to owner verification. The earlier device-discovery verification is documented separately in [device discovery testing](../testing/device-discovery.md).
- See [Home screen](home.md) for the implementation scope and [UI verification](verification.md) for the Windows runtime screenshot and Android build result.
