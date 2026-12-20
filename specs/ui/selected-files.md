# Selected Files Screen

## Header and summary

The mobile screen uses a 58 px app bar with a left-inset Back button, localized “Selected Items” title, and aggregate size. It does not show a separate Close button.

## File list and rows

- `src/ui/send/recipients.rs` renders a rounded, bordered file group using NSH `scroll()` and `virtual_list()` with stable item IDs and estimated row size.
- Empty state uses a compact 64 px list area. With items, the list height is row-count based: 48 px per row, capped at five visible rows / 240 px. Additional rows scroll inside the group. Recycled row content binds its current Position and draft item reactively, including after removals.
- Each mobile row is 48 px high with a fixed 32 px category icon, one-line ellipsized filename, a stable right-aligned size column and a 44 px Remove button.
- Rows appear immediately as Pending after paths return from the picker/drop handler. Background metadata updates the row to a readable size, partial folder size, unknown/unavailable size or an error state.
- The file icon maps common image, video, audio, archive and document types to the shared outline icon/color set; unknown extensions use the general file icon.
- Add More has a 44 px touch target and is disabled while metadata is pending. Remove cancels the row's metadata scan before removing its item.

## Empty, loading and error states

The empty state offers a concise “No items selected yet” message. Pending metadata is shown within the corresponding row, avoiding a second global spinner. Failures show an item-level translated status and an inline notice; unknown file size settles to an explicit unavailable value rather than remaining on a loading label.

## Footer and insets

The selected list, device section and notices share one scroll view. Send and Cancel remain outside it in a fixed footer so the primary action stays visible. The mobile shell applies safe-area spacing; the footer has 16 px inner padding. Android rendering and system inset behavior have not been runtime-verified by the agent.

## Windows composition

Desktop uses the same draft model with a dedicated compact row composition in `src/ui/send/confirmation/items.rs`. The grouped list has 40 px rows, 28 px colored type icons, a flexible ellipsized filename, a 76 px right-aligned size column and a 28 px Remove target on one line. Separators appear only between rows. Text payloads show a localized Text message label; user contents are retained and only a bounded preview appears in the tooltip.

The list has 4 px padding, grows by item count and caps at five visible rows or the current height budget. A short list uses regular rows and has no scroll view; only overflow creates NSH virtual_list with stable ItemIds. Only visible row data is cloned, and metadata updates read the current draft. The dialog body and device section are fixed and never scroll. Remove updates count, size and send availability immediately. Unknown sizes retain localized statuses and tooltips instead of displaying zero.

A full-width 32 px Add more files button sits below the list and appends through the existing native picker. Text drafts can append local files without discarding text or the selected recipient. Details and current visual verification limits are in [send-confirmation-dialog.md](send-confirmation-dialog.md).
