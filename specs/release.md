# Desktop releases

The publish job also creates signed update manifests and archives. Configure
`DOSEND_UPDATE_SIGNING_KEY` before publishing as described in
[Application updates](updates.md). Missing or mismatched keys stop publication.

The desktop pipeline targets Windows, macOS and Linux only. It builds the
tagged commit on native GitHub-hosted runners. Android, iOS, web and Cloudflare
are outside this workflow. No release is published by a manual run unless
**Publish** is enabled.

## Packages

| Target | Runner | Outputs |
| --- | --- | --- |
| Windows x64 | windows-2025 | per-user EXE setup, portable ZIP |
| Windows ARM64 | windows-11-arm | per-user EXE setup, portable ZIP |
| macOS Apple Silicon | macos-15 | DMG, ZIP of the app bundle |
| macOS Intel | macos-15-intel | DMG, ZIP of the app bundle |
| Linux x64 | ubuntu-24.04 | DEB, RPM, AppImage, tar.gz |
| Linux ARM64 | ubuntu-24.04-arm | DEB, RPM, AppImage, tar.gz |

These are configured targets. Successful Actions runs and testing on the
destination systems are still required to establish runtime compatibility.
Standard runners may consume the repository's included Actions quota.
No larger or paid runner is configured.

Artifact names follow `Dosend-v{version}-{platform}-{arch}`, followed by
`-setup.exe` or `-portable.zip` on Windows and the package extension on other
platforms. The final download includes `SHA256SUMS.txt` and
`release-manifest.json` with the commit, actual file sizes, hashes, signing
and notarization status.

## Versions and toolchain

Cargo.toml and nsh.json must have the same SemVer version as the tag, without
the leading `v`. Increase nsh.json's build number when appropriate for
platform bundle metadata. Numeric version components must fit Windows version
resources. Prereleases such as `v1.1.0-rc.1` are marked as prereleases.
The workflow pins Rust 1.98.0, NSH 0.7.2 and Node 24. It checks Cargo.lock and
uses the existing release profile. Cargo registry, Git and build caches are
partitioned by runner OS, architecture and toolchain.

NSH packages the app with these commands on the matching host

~~~sh
nsh package --target windows --out .nsh/out/windows
nsh package --target macos --arch arm64 --out .nsh/out/macos
nsh package --target macos --arch x86_64 --out .nsh/out/macos
nsh package --target linux --format appimage --out .nsh/out/linux/native
bash scripts/release/linux/package.sh x64
~~~

The packaging scripts add validation and platform-specific distribution
steps. Windows requires MSVC and the Windows SDK, Inno Setup 6 and Visual
Studio's redistributable CRT files. The script copies the release CRT beside
the executable, includes it in both packages and sets executable version
metadata before signing. The installer preserves NSH's app ID, shortcuts,
uninstaller and per-user upgrade behavior. NSH does not provide MSI for this
project, so no MSI is published. The existing separate
`scripts/package-windows-msix.ps1` remains available for MSIX identity and
Bluetooth/proximity capabilities. An EXE install has no MSIX identity;
Windows features requiring package identity may need the separately signed
MSIX and a matching publisher certificate.

macOS needs Xcode command-line tools. NSH produces the complete app bundle;
the script uses hdiutil for a drag-to-Applications DMG and ditto for ZIP.
NSH's baseline is macOS 14. The unconfigured signing case uses NSH's ad-hoc
signature and is not notarized. Gatekeeper may restrict distribution.

Linux uses Ubuntu 24.04 as the build baseline, with GTK 4.14+, Pango and
WebKitGTK 6.0 development packages. The NSH Linux runtime requires glibc
2.39 or newer. AppImage still needs system GTK and WebKitGTK. DEB/RPM declare
their package dependencies. The tarball includes the NSH resources and a
runtime README. AppImageTool 1.9.1 and the 20251108 runtime are pinned and
verified by SHA-256. NSH 0.7.2 rejects deb/rpm format flags on the CLI,
so the Linux script builds DEB with dpkg-deb and RPM with rpmbuild.
The build checks package metadata, architecture,
desktop entries, archive integrity and shared libraries.

The repository uses the Dosend icon at
`assets/brand/dosend-icon.png` and application ID `com.dosend.app`.
The application uses native NSH UI and system file pickers. WebView2 is
required for NSH web views, which the current native UI does not use.
Network discovery, TCP/TLS and QUIC still depend on OS networking and firewall
permissions. The existing native Wi-Fi Direct/Bluetooth adapters target
Windows and Android. macOS/Linux feature parity and camera permissions are
unverified. This pipeline adds no platform implementations.

## Signing

All signing is optional. Configure repository Actions secrets as needed.

| Secrets | Purpose |
| --- | --- |
| `WINDOWS_CERTIFICATE_BASE64`, `WINDOWS_CERTIFICATE_PASSWORD` | Authenticode PFX and password |
| `MACOS_CERTIFICATE_BASE64`, `MACOS_CERTIFICATE_PASSWORD`, `MACOS_SIGN_IDENTITY` | Developer ID Application PKCS#12 and identity name |
| `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD` | Optional Apple notarization credentials, requiring Developer ID signing |

Encode certificate files locally with
`[Convert]::ToBase64String([IO.File]::ReadAllBytes('certificate.pfx'))` and
store the result in the appropriate GitHub secret. Never commit certificates
or passwords. A partial signing configuration fails the build. Windows
signs the executable before building the installer, then signs the installer.
macOS signs the bundle, optionally notarizes and staples the app and DMG.
Unsigned Windows packages may trigger SmartScreen. Linux packages are
unsigned. Checksums verify file integrity and do not establish publisher trust.

## Verification and updates

The platform jobs validate package structure before upload. Windows CI also
performs a silent install/uninstall on its disposable runner. macOS checks
the bundle signature, architecture and DMG/ZIP integrity. Linux checks ELF
architecture, package metadata, libraries and archive structure. These
checks do not establish GUI behavior on every OS. No local non-Windows
runtime verification is performed by the agent.

The current nsh.json has no NSH updater feed or signing key configured.
The release manifest is for distribution and integrity checking. It does not
enable automatic updates or replace NSH's signed update manifest. If an
updater is introduced, configure and verify the official signed-package
protocol separately before enabling it.

## Run without publishing

After the workflow files are on GitHub, open **Actions → Dosend desktop
release → Run workflow**, enter an existing version tag and leave **Publish**
unchecked. The workflow builds the tag's exact commit and uploads a
`desktop-release` artifact. All six targets must succeed.

For local script checks on Windows

~~~powershell
node scripts/release/common/validate-version.mjs v0.1.1 --project
node --test scripts/release/common/release.test.mjs
./scripts/release/windows/package.ps1 -Arch x64
~~~

Use the actual version and architecture. The last command requires NSH,
Rust, Inno Setup and the MSVC redistributable tools. Its outputs are in
`.nsh/out/windows`. CI's installation smoke test is restricted to runners
with `RUNNER_TEMP` configured.

## Publish a release

1. Update Cargo.toml and nsh.json together and commit the intended changes.
2. Review the version and ensure the tag and release do not already exist.
3. Push an annotated tag. For the current version, the commands are

~~~bash
git tag -a v0.1.1 -m "Dosend v0.1.1"
git push origin v0.1.1
~~~

A tag push authorizes the workflow to publish after every required package
passes. Alternatively, select an existing tag in the manual workflow and
enable **Publish**. The job verifies the remote tag again, creates a draft,
uploads assets and publishes only after upload succeeds. It never overwrites
a release or tag. A failed upload may leave a draft. Inspect it and remove it
manually before retrying if appropriate. Release notes use GitHub's
generated change list and include installation guidance.

## Installation and integrity

Run the Windows setup or extract the entire portable ZIP. On macOS open the
DMG and drag Dosend to Applications, or extract the ZIP. On Linux use
`sudo apt install ./package.deb` or `sudo dnf install ./package.rpm`.
For AppImage, run `chmod +x package.AppImage` before launching. For tar.gz,
extract the entire archive and run `./Dosend` inside the Dosend directory.

Verify downloads against the matching line in SHA256SUMS.txt

~~~powershell
Get-FileHash .\Dosend-v0.1.0-windows-x64-setup.exe -Algorithm SHA256
~~~

~~~bash
sha256sum -c SHA256SUMS.txt
~~~

On macOS, use `shasum -a 256 filename` for individual files. A missing
installer usually indicates Inno Setup was unavailable. Missing Linux
libraries require the distribution's GTK/WebKit packages. For signing errors,
check certificate validity, subject, secret pairs and Apple notarization
access. Runner availability or a native compilation error blocks publication.
Review the failed job's logs before retrying.
