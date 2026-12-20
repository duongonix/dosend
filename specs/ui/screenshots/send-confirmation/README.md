# Confirmation visual verification

The reference is `specs/images/send-files-flow.png`, upper-right dialog.

No accepted screenshot is stored for this revision. The Windows capture overlapped an active native file picker, and the tool reported user input in the target window. The user then selected “Tôi sẽ tự kiểm tra giao diện” (I will test the interface myself). Agent UI automation stopped. No personal file was selected by the agent, and no composite screenshot containing personal content was saved.

## Owner preview

Build the isolated preview with:

```powershell
cargo build --target x86_64-pc-windows-msvc --offline --example send_confirmation_preview
```

Run `target/x86_64-pc-windows-msvc/debug/examples/send_confirmation_preview.exe`. It renders the actual desktop shell and confirmation components using isolated fixtures. F6 switches English/Vietnamese without saving a user preference; F7 cycles scenarios:

1. Three files.
2. One file.
3. Fourteen files.
4. Folder with a real nested-file size.
5. Text.
6. Mixed file/folder/text.
7. Long Vietnamese/Chinese filename.
8. Unavailable size.
9. No devices.
10. One device.
11. Many devices.
12. Selected device disconnected.

The preview-only fixtures are created under `target/confirmation-fixtures`. The first file/folder scenarios use real metadata; the large-list and discovery scenarios use isolated synthetic fixtures. They do not transmit data.

Check reference proportions, filename/size columns, radio selection, Add more and Remove, both locales, resizing/maximize and available DPI settings. Native picker completion, Explorer drag-and-drop and visual/DPI behavior remain owner checks. Suggested screenshot names are `desktop-send-confirmation-en.png`, `desktop-send-confirmation-vi.png`, `desktop-send-confirmation-single-file.png`, `desktop-send-confirmation-multiple-files.png`, `desktop-send-confirmation-folder.png` and `desktop-send-confirmation-text.png`.
