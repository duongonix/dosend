# Retired Firebase backend archive

The Firebase runtime is no longer used by the native app or Cloudflare Worker. On 2026-12-18, unused local Firebase project configuration, database-rule copies, the one-time import script, and the unreferenced Worker helper were removed from this repository. No remote Firebase database, deployed rules, or credentials were changed.

The historical D1 import is recorded as `firebase-cutover-v1`. A read-and-migrate lookup for the legacy local key `firebase-device-id-v1` remains in `src/services/cloudflare/device_id.rs` solely to preserve existing native installations' public Device IDs. It does not access Firebase. Removing that compatibility path may assign existing devices a new identity and break their current friendship records.

See [internet-p2p.md](internet-p2p.md) for current signaling architecture and verification limits.
