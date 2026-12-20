# Send Files UI — Windows

## Content Selection dialog

The Send Files action overlays the full desktop shell with a translucent scrim and centered 464 × 566 elevated panel. The Home composition stays mounted behind it. The panel has Back/title/Close, instruction text, equal Files/Folders/Photos & Videos/Text & Clipboard cards, a native drop zone, inline errors and Cancel. Selecting Files, Folders or Photos & Videos opens the matching native picker immediately; selecting Text & Clipboard opens the text composer. A successful picker result moves directly to Selected Files and nearby devices. There is no Continue button on this category screen.

## Selected Items and Recipients dialog

After selection/drop, the official NSH Dialog presents a centered 420 px confirmation panel. It uses compact single-line file rows, left-aligned count/right-aligned aggregate size, a full-width Add more files button, compact RadioGroup device rows and fixed right-aligned Cancel/Send actions. Height is derived from content and capped to the window; lists are bounded. The shared discovery snapshot remains fixture-backed and explicitly marked Preview data. Send also validates current recipient availability, pending/error metadata and conflicting transfer state. See [send-confirmation-dialog.md](send-confirmation-dialog.md).

## Interaction and style

Both dialogs use the existing theme and shared outline icon set. Escape closes the active dialog/flow. NSH Buttons provide keyboard activation and accessible labels for cards and actions. The native Windows picker opens from the file/media/folder actions. The full-screen shell and the modal backdrop each accept file drops; the drop zone adds drag-over feedback.

Newly selected files render as pending rows before their background metadata scan finishes. Items update in place when metadata resolves. Visual measurements are in `send-files-reference-analysis.md`; screenshot and direct Explorer-drop verification status is in `verification.md`.
