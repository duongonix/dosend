#!/usr/bin/env bash
set -euo pipefail
arch=$1
case "$arch" in arm64) nsh_arch=arm64;; x64) nsh_arch=x86_64;; *) exit 1;; esac
out="$PWD/.nsh/out/macos"
mkdir -p "$out"
keychain=
temporary=
original_keychains=()
cleanup() {
  if [[ -n "$keychain" ]]; then
    security list-keychains -d user -s "${original_keychains[@]}" || true
    security delete-keychain "$keychain" || true
  fi
  if [[ -n "$temporary" ]]; then rm -rf "$temporary"; fi
}
trap cleanup EXIT
signing=ad-hoc
notarization=not-notarized
if [[ -n "${MACOS_CERTIFICATE_BASE64:-}${MACOS_CERTIFICATE_PASSWORD:-}${MACOS_SIGN_IDENTITY:-}" ]]; then
  : "${MACOS_CERTIFICATE_BASE64:?Missing certificate}" "${MACOS_CERTIFICATE_PASSWORD:?Missing certificate password}" "${MACOS_SIGN_IDENTITY:?Missing signing identity}"
  temporary=$(mktemp -d)
  chmod 700 "$temporary"
  keychain="$temporary/dosend.keychain-db"
  while IFS= read -r line; do
    line=${line#*\"}; line=${line%\"*}
    [[ -n "$line" ]] && original_keychains+=("$line")
  done < <(security list-keychains -d user)
  password=$(openssl rand -hex 24)
  security create-keychain -p "$password" "$keychain"
  security unlock-keychain -p "$password" "$keychain"
  security set-keychain-settings -lut 21600 "$keychain"
  printf '%s' "$MACOS_CERTIFICATE_BASE64" | base64 -D > "$temporary/certificate.p12"
  security import "$temporary/certificate.p12" -k "$keychain" -P "$MACOS_CERTIFICATE_PASSWORD" -T /usr/bin/codesign
  security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$keychain" >/dev/null
  security list-keychains -d user -s "$keychain" "${original_keychains[@]}"
  signing=developer-id
fi
if [[ -n "${APPLE_ID:-}${APPLE_TEAM_ID:-}${APPLE_APP_PASSWORD:-}" ]]; then
  [[ "$signing" == developer-id ]] || { echo 'Notarization requires Developer ID signing'; exit 1; }
  : "${APPLE_ID:?Missing Apple ID}" "${APPLE_TEAM_ID:?Missing team ID}" "${APPLE_APP_PASSWORD:?Missing app password}"
fi
if [[ "$signing" == developer-id ]]; then
  nsh package --target macos --arch "$nsh_arch" --out "$out" --sign "$MACOS_SIGN_IDENTITY"
else
  nsh package --target macos --arch "$nsh_arch" --out "$out"
fi
app="$out/Dosend.app"
test -f "$app/Contents/Info.plist"
node scripts/release/common/inspect-binary.mjs macos "$arch" "$app/Contents/MacOS/Dosend"
/usr/libexec/PlistBuddy -c 'Print CFBundleIdentifier' "$app/Contents/Info.plist" | grep -Fx com.dosend.app
version=$(node -p "require('./nsh.json').version")
bundle_version=$(/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' "$app/Contents/Info.plist")
[[ "$bundle_version" == "$version" || "$bundle_version" == "${version%%-*}" ]] || { echo 'Bundle version mismatch'; exit 1; }
test -f "$app/Contents/Resources/AppIcon.icns"
codesign --verify --deep --strict "$app"
if [[ "$signing" == developer-id ]]; then
  codesign -dv --verbose=4 "$app" 2>&1 | grep 'Authority=Developer ID Application:'
fi
otool -L "$app/Contents/MacOS/Dosend"
if [[ -n "${APPLE_ID:-}" ]]; then
  ditto -c -k --sequesterRsrc --keepParent "$app" "$out/notarize.zip"
  xcrun notarytool submit "$out/notarize.zip" --apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" --password "$APPLE_APP_PASSWORD" --wait
  xcrun stapler staple "$app"
  xcrun stapler validate "$app"
  rm "$out/notarize.zip"
  notarization=notarized
fi
ditto -c -k --sequesterRsrc --keepParent "$app" "$out/Dosend.zip"
tar -czf "$out/Dosend-update.tar.gz" -C "$out" Dosend.app
temporary_dmg=$(mktemp -d)
trap 'rm -rf "$temporary_dmg"; cleanup' EXIT
ditto "$app" "$temporary_dmg/Dosend.app"
ln -s /Applications "$temporary_dmg/Applications"
hdiutil create -volname Dosend -srcfolder "$temporary_dmg" -ov -format UDZO "$out/Dosend.dmg"
if [[ "$notarization" == notarized ]]; then
  codesign --sign "$MACOS_SIGN_IDENTITY" --timestamp "$out/Dosend.dmg"
  xcrun notarytool submit "$out/Dosend.dmg" --apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" --password "$APPLE_APP_PASSWORD" --wait
  xcrun stapler staple "$out/Dosend.dmg"
  xcrun stapler validate "$out/Dosend.dmg"
fi
hdiutil verify "$out/Dosend.dmg"
unzip -tq "$out/Dosend.zip"
printf '{"signing":"%s","notarization":"%s","minimumOs":"macOS 14 (NSH baseline)"}\n' "$signing" "$notarization" > "$out/release-status.json"
