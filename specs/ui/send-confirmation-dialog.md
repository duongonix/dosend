# Desktop Send Files confirmation

## Reference and scope

The upper-right dialog in `specs/images/send-files-flow.png` is the visual reference. Its original frame is approximately 357 × 458 image pixels. The implemented desktop surface uses 420 logical pixels of width; this preserves the compact vertical composition while accommodating English and Vietnamese text. The red annotation is not part of the UI.

RecipientSelection keeps its compact fixed composition. The Colorful Bento visual theme is shared with the rest of the desktop and mobile UI.

## Structure and dimensions

`src/ui/send/confirmation/` separates the dialog shell, selected-item section, device section and controls. The structure is:

- One official NSH Dialog host in `desktop_layer`, retained across content selection, text composition, confirmation and native picker round-trips. Its animation is None; each step reuses the existing Dosend backdrop and file-drop handlers.
- Header: Back, Send Files, Close; 44 px high, 19 px semibold title, 32 px icon targets.
- Fixed body: count/size summary, grouped file list, full-width Add more files, divider, device heading and radio list, inline notice. Only an overflowing file list creates a scroll view.
- Fixed footer: Cancel and Send, aligned right with a 10 px gap.

The panel has 22 px horizontal padding, 12 px top padding, 14 px bottom padding, a 28 px radius and no decorative border. Its height is derived from the bounded file/device list heights and current notices, capped to the available window height with 18 px outside margin. Three items and three devices request approximately 531 px; one item requests approximately 451 px. Width is capped to the available window space so very narrow windows may render below the preferred 360 px minimum.

Files use 44 px rows, a 28 px icon, flexible single-line filename, 76 px size column and 28 px Remove target. The grouped list has 4 px padding and shows at most five rows (228 px including padding). Add more is 32 px high and appears 6 px below the group.

Devices use fixed 48 px rows with 4 px gaps and no scroll container. The footer has 20 px top spacing; both buttons are 40 px high. Cancel is 108 px wide and Send is 170 px wide.

The body, device list, header and footer do not scroll. File viewport height is capped by five rows and the current window budget after fixed controls. A short file list uses ordinary rows without a scroll container; only overflow uses NSH virtual_list with stable ItemIds. The rest of the dialog stays fixed while that list scrolls.

## Colors and reused components

Tokens live in `src/ui/theme/send_confirmation.rs` and follow the shared Colorful Bento palette: near-black page, charcoal grouped surfaces, white text, lime selected-device and primary-action fills, and dark neutral secondary controls. Selected device labels switch to dark text for contrast; no active border or check indicator is drawn.

The shared primary-button implementation has a compact confirmation variant. Enabled Send uses a solid lime fill with dark text; its disabled state uses a charcoal fill and muted text. No UI gradient is used.

NSH 0.7.2 source was inspected for Dialog, Button, Radio, RadioGroup, Tooltip, scroll and virtual_list. Dialog is an unstyled modal host. Recipient rows now use native Button actions with the same visual dot: a checked Radio does not emit Change on a repeated press, which would prevent sending to a recipient preselected from Home. No standalone compact grouped file-row or separator control is exported by the installed base library, so those use supported view/text/SVG primitives. Tooltips use supported element tooltips. No new UI framework or runtime dependency was added.

Official references: [Native Shell](https://nsh.dev/docs/), [rust-i18n](https://github.com/longbridge/rust-i18n). Version-matched local crate source is authoritative for the pinned 0.7.2 API.

## Behavior

Back preserves the draft and returns to content selection without replacing the modal host. Close and Cancel use the existing cancellation path. A `picker_open` signal distinguishes OS picker ownership from metadata loading: native modal close requests and app Escape are ignored while the picker owns input. Outside a picker request, normal native cancellation still closes the flow. The host does not dismiss itself on Escape/backdrop press before app state handles the event. Remove cancels only the item's scan and removes it from the draft; it never deletes the source. Removing the final Pending item immediately recomputes the busy state.

Add more invokes the existing native picker and appends to the draft, preserving its recipient and existing item IDs. Picker cancellation leaves that draft untouched; repeated selections deduplicate only newly added entries. Repeated open-flow commands while a draft is active are idempotent, so a leaked Home action cannot reset the list. A text draft opens the Files picker when adding files, preserving the text payload. Duplicate identity and root-owned metadata workers remain in place. Modal backdrop file-drop handlers remain active.

Send derives its label from the actual file/folder/text mixture. Both UI and command validation require readable resolved items, a currently available recipient, no picker/metadata busy state and no active or paused conflicting transfer. Submission now sends a real metadata-only request through the existing pinned HTTPS endpoint. Row presses and Send share the same guarded command; waiting/ACK states do not create progress, TransferSession or history. See `specs/protocol.md`.

## Verification and owner handoff

Windows source checks and automated state tests are recorded in `specs/testing/send-files.md`. The isolated `send_confirmation_preview` example renders the real desktop shell with fixture drafts; it is not loaded by the product entry point.

The preview was built and launched. Screenshot capture overlapped an active native file dialog and the Windows tool reported “user input was detected in this window”. The user then explicitly chose to perform UI checks themselves. Agent UI input stopped. No stable reference-comparison screenshot was saved, and visual fidelity, resize behavior, native picker completion, Explorer drops and DPI at 100/125/150 percent remain manually unverified.

No non-Windows application or emulator was launched.
