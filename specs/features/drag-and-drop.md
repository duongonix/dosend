# File Drag and Drop

## Native Shell integration

Windows uses NSH 0.7.2 `on_file_drag_enter`, `on_file_drag_leave` and `on_file_drop`. NSH registers and cleans up the native OLE `IDropTarget`; Dosend does not install a second target, subclass a window or register global hooks.

The desktop shell has a full-window drop listener. Full-screen Send Files and regular dialog backdrops now also register listeners. This gives NSH's hit-test a drop target at the surface that is visually covering the app, while the Send Files drop zone keeps its more local hover styling. Drops remain accepted over the custom title bar, sidebar, main content and open dialogs.

## Behavior

- On Home, a drag over the app shows the blue drop overlay. A successful drop opens Selected Files and Recipient Selection without a Continue action.
- During Send Files, a drop anywhere on the backdrop appends local paths to the current draft; the drop zone also updates its border, surface, icon and label on drag enter/leave.
- Paths are parsed from absolute `file:` URLs into `PathBuf`. Metadata and recursive folder-size work run off the UI thread. Valid entries remain selected if invalid/non-local URIs are skipped.
- Dropped folders are scanned recursively; symlinks are not followed. Duplicate detection runs against the current draft and within each batch.

## Limits and verification

Only local filesystem paths supplied by NSH are accepted; browser attachments or content-only drops without a local file URL are not filesystem paths. Device-card targeting is not implemented; the user still confirms a recipient and Send.

The app window was not exposed to Windows UI automation during this run, so Explorer drag-and-drop could not be manually exercised. Windows code compilation and headless tests do not prove the live OLE interaction. Android does not use this desktop drop flow and was not inspected by the agent.
