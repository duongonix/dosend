# Application updates

On startup Dosend checks the repository's latest stable release through the
GitHub release redirect. Versions are compared as SemVer. Offline checks leave
the application usable and are retried at the next startup. A newer release
adds a download button beside App Info. The dialog shows the version and release
notes. Legacy releases use the public Atom feed for notes.

Desktop installations created by NSH can update automatically when the
installation is writable and the release has a matching signed manifest and
platform archive. The app verifies the manifest with the public key in
`nsh.json`, verifies the archive's SHA-256 and size, installs it with NSH and
restarts. Active transfers must finish first. Unsupported or read-only
installations, development hosts and legacy releases offer the release page.
Mobile currently checks and displays releases, then opens the release page.
The desktop workflow does not publish mobile packages.

## Signing and publishing

The public key in `nsh.json` belongs to the release signing key. Keep the
private key offline or in the ignored local `.secrets/dosend-update.secret`
file and back it up securely. Do not commit it. Configure the repository Actions
secret `DOSEND_UPDATE_SIGNING_KEY` with its contents. With GitHub CLI installed
and authenticated, run in PowerShell from the repository root

```powershell
Get-Content -Raw .secrets/dosend-update.secret | gh secret set DOSEND_UPDATE_SIGNING_KEY --repo duongonix/dosend
```

The publish job signs `latest.json`, validates the signature against the
committed public key and checks the six platform archives before publishing.
Publishing fails if the secret is missing or mismatched. Do not regenerate the
key for a normal release. Existing installations trust the public key they
shipped with, so key rotation requires a migration release.

Windows and Linux use the portable application archives. macOS also publishes
a tarball containing the signed app bundle for the updater. System-managed
packages may require the OS package manager. Release installation and restart
on macOS and Linux require platform verification by the user.
