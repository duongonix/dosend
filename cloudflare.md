# Dosend Cloudflare runtime configuration

appURL: "https://dosend.duongonixx.workers.dev/"
signalingURL: "https://dosend-signaling.duongonixx.workers.dev/"

The signaling Worker and its D1/SQLite Durable Object bindings contain no Firebase credentials. Public app configuration contains endpoints only; signing keys and device sessions stay on the device.
