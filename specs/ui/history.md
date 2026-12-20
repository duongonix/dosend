# Transfer History

History renders persisted transfer records from the local application storage; it does not use demo fixtures. Records are created from terminal snapshots emitted by the real accepted-transfer engine and contain one row per requested item, including direction, peer, declared or transferred size, local timestamp, file kind, and completed/failed/cancelled result. Transfer response tokens and file contents are never stored in history.

The app loads the newest 256 records on startup and stores updates locally so they survive restart. The existing filters and search operate on these records. Clear History removes the local records from both the current view and storage.

History uses the shared centered 700 logical px maximum-width page on Windows and mobile. Dates and times use the device's local timezone and the selected app language.

Windows is the agent verification platform; behavior on macOS, Linux, Android, and iOS remains for owner verification.
