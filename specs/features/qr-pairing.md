# Device QR cards

Each installation uses its existing persisted UID and TLS certificate identity. On startup Dosend creates a stable device card and stores its encoded value locally. The card contains the app name, protocol version, UID, device name, platform, certificate fingerprint and the public Device ID when registered. Renaming the device updates the card while preserving its UID and certificate. If the Cloudflare Device ID has not been assigned yet, it is omitted; the card is regenerated when displayed after registration.

The wire format is `dosend://device?v=1&data=BASE64URL` with UTF-8 JSON. The QR has no expiry, network address, token, PIN or private key. Its content is deterministic for the same card.

The QR dialog exports a high-resolution black-and-white PNG with a four-module quiet zone. Desktop uses the native save dialog; Android uses the system document creator. iOS presents the system share sheet so the user can save to Files. Export never sends the card to a server.

Connect opens the native image picker. PNG, JPEG, WebP and BMP are decoded locally with an 8 MiB encoded limit, 4096-pixel dimension limit and bounded decoder allocations. The parser validates the card and rejects conflicting identities and ambiguous images. A successful import persists the card in local storage, closes the dialog and opens Devices → Connected with a success toast. Reimporting the same identity updates its name without creating a duplicate.

Cards are untrusted metadata. A saved card is initially offline; an existing discovery result with the same UID and certificate fingerprint supplies the verified online route. Normal TLS authentication and transfer approval remain required. Image import does not create an Internet friendship or establish a network connection by itself.

Live camera scanning, clipboard scanning, temporary LAN QR invitations and QR-specific Worker endpoints are intentionally absent.
