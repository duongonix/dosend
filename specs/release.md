# Native releases

GitHub Actions builds Windows x64/ARM64, macOS x64/ARM64, Linux x64/ARM64
and Android ARM64/ARMv7. iOS and the independently maintained web app are
outside this pipeline. The matrix uses native hosted runners. A workflow
definition alone does not verify a platform.

## Release procedure

1. Update the version in Cargo.toml and nsh.json together. Increase the
   integer build number in nsh.json for every Android release.
2. Configure the Android signing secrets below in repository Actions settings.
3. Run CI. Optionally run Build native packages manually with the exact commit
   SHA and version to check packaging without publishing.
4. Create and push an annotated version tag, for example `v0.1.0`, after
   approving the version. The release workflow validates the tag and builds
   its exact commit.
5. The workflow collects verified packages, generates SHA256SUMS.txt and
   release-manifest.json, creates a draft, uploads assets and publishes it.
   Prerelease tags are marked as prereleases. Existing releases are never
   overwritten. A failed upload may leave a draft that needs inspection.

## Signing and outputs

Android requires `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`,
and `ANDROID_KEY_ALIAS`. Use the existing release keystore with a compatible
key password. Never commit a keystore. The temporary keystore is removed after
the job. APK signatures and AAB signatures are checked in CI.

Windows packages are unsigned ZIPs and, when Inno Setup is available, EXE
installers. macOS ZIPs contain ad-hoc signed apps and are not notarized.
Linux packages are DEB and tar.gz; GTK 4.14+ and applicable WebKitGTK and
GStreamer libraries are required on the destination system. Installer,
notarization and runtime behavior must be verified before claiming support.

The release manifest records actual sizes, SHA-256 hashes, architecture and
signing status. Verify downloaded files against SHA256SUMS.txt. Checksums
alone do not authenticate an update; retain the existing updater signature
verification requirements.

Do not publish if required builds or signing checks fail. Website deployment
and Cloudflare backend deployment remain separate.
