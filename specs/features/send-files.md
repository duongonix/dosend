# Send Files

## Current flow

Home → Content Selection → native picker/text composer → Selected Items and Recipients → real metadata request → waiting for the recipient. Explicitly pressing a confirmation recipient row sends the request. Send and Retry use the same guarded command. Home device clicks only open the flow; discovery, rendering, metadata updates and locale changes never send.

Files/Folders/Photos & Videos open the appropriate native picker without a category Continue button. Text & Clipboard has its composer. Successful selection preserves one desktop dialog host. Add more appends to the same shared draft with stable item IDs; picker cancellation preserves all previous items. Windows drops use NSH native file-drop events. Only an overflowing desktop file list scrolls.

Desktop file metadata/folder scanning runs off the UI thread under App's owner, with cancellation/generation checks and a 30 second watchdog. Android uses the existing NSH activity-result bridge and a narrow ContentResolver adapter to query metadata and retain opaque URI access, without copying file contents. Mobile rows are compact single-line 48 dp rows, with a content-driven group capped at 240 dp. Unknown sizes remain localized unknown values.

The Send and Send P2P buttons independently show the waiting label for the request they initiated, on desktop and mobile. The other action retains its label while disabled. P2P uses the shared NSH-rendered SVG send icon. Toast text and its semantic icon are vertically centered.

## Real request boundary

Requests reuse the mDNS/manual registry's UUID, endpoint and TLS certificate pin and extend the existing HTTPS listener. The allowlisted wire DTO contains metadata only: IDs, sender identity claim, item names/kinds/sizes/MIME, checked count/total and expiry. Storage paths, Android URIs/grants and text contents stay local.

A real received/duplicate ACK means the running receiver registered the request, not that it accepted a transfer. Global incoming notices render the actual metadata on any page and offer Dismiss only. Optional NSH native notifications never replace the in-app notice and permission denial does not block it. Sender waiting expires at 60 seconds; repeated clicks cannot submit duplicate active requests, and an unchanged failed retry reuses its ID until expiry.

This phase never creates transfer progress/history, streams a file, writes a destination or implements Accept/Decline. The app-root simulated timer was removed, and manual Receive now shows a readiness explanation rather than sample files. Authenticated pairing, receiver acceptance, streaming, destination selection, durable history and background/terminated-app delivery remain future work.

See [protocol and security limits](../protocol.md), [architecture](../architecture/send-flow.md), [Android UI](../ui/send-files-android.md) and [verification](../testing/transfer-requests.md).
