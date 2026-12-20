# Android folder selection

The folder picker uses Android's Storage Access Framework tree grant. Dosend enumerates child documents recursively on a blocking worker and adds each file to the send list. Nested names retain the selected folder and subfolder structure. Each file keeps its own opaque content URI for streaming through the existing transfer engine.

Tree metadata is optional. If the provider cannot supply the root display name, Dosend uses a safe name derived from the tree ID or the fallback `Folder`. JNI local references are released per directory, row and file. The traversal rejects unsafe names, cycles and excessive trees, and respects the transfer limit of 256 files and 1,024 directories. An empty selection leaves the picker flow in place and shows a notification.

The shared traversal is covered by Windows unit tests. Android provider behavior and runtime selection remain for the owner to verify under the platform testing rules.
