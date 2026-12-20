# Send recipient selection

## State and provider

`AppState::discovery` holds one reactive `DiscoverySnapshot`: live devices, discovery status and local-device details. Production screens start empty and never insert mock peers; demo fixtures are test-only or explicit debug preview data. Home, Devices and Send recipient lists all consume this shared snapshot.

Both recipient compositions consume the shared device state. The discovery controller updates the live snapshot from mDNS/DNS-SD observations and verified TLS identity probes; manual local-IP probes use the same registry. QR-verified peers are kept in a separate in-memory collection and are reconciled against discovery. Discovery does not start file transfer and does not automatically trust peers.

The Devices page and both send-recipient layouts share the History screen's horizontal filter-chip treatment and the same three tabs: Recent (currently discovered peers not in the QR-verified list), Connected (QR-verified peers), and Favorites (saved devices, matched by UUID and certificate fingerprint). Device tab selection is shared across these views. Favorite records retain a display name, platform and device kind so saved entries remain visible while offline or after restart; a saved entry stays disabled for sending until its exact certificate fingerprint is currently verified on an available route. Older favorite records with no display metadata remain compatible and use the localized generic device name.

## Device rows

The send dialog uses a full 56 px row with a 34 px platform icon, single-line device name and verified connection-method tags. Names and status come from the exact device identity in the shared state. The selected stable device ID remains in SendDraft.

Selected rows use a solid lime fill with dark text; unselected rows use charcoal. Rows have no border. Hover and keyboard focus use subtle fills without changing selection semantics. The Devices page uses the existing information card rows, while the send list stays selectable.

Rows use 4 px gaps and no device scroll container. The dialog body is fixed. Only the selected-file list can scroll when it exceeds its available height, per the latest owner instruction.

## Availability and status

Searching with no results, no devices and errors use compact localized messages. Refresh requests another mDNS browse cycle. Failed status text is localized; raw provider error details are not rendered. Current runtime evidence is partial: Windows once observed an Android emulator advertisement as Offline, while a later paired run showed empty lists on both platforms. This UI behavior is recorded in `../testing/device-discovery.md` and is not a claim of mutual interoperability.

Reordering preserves the selected stable ID. If the selected device is removed, unavailable, or discovery is no longer Ready, its selection becomes invalid and Send disables. The draft is retained and a disconnected message prompts another choice. No different device is silently selected. An unavailable row is disabled.

`AppState::recipient_available` and `AppState::can_send` are shared by the UI and submission command, so validation cannot be bypassed by a stale enabled button.

## Connection method tags

A compact “Local network” tag appears only when the registry contains at least one TLS-verified route for that device. The same shared tag component is used in the device list and send confirmation; it does not add route details to the existing selection dialog. The app does not label a route Wi-Fi or Ethernet because the current candidate does not carry a verified physical-interface type. Wi-Fi Direct and BLE are not shown as available.

## Verification

Automated NSH component-context tests check reorder/disconnect, loading/error invalidation, preserved items and immediate revalidation after removing a Pending item. The user owns direct Windows visual checks for this revision and all non-Windows runtime checks.
