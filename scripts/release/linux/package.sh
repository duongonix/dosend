#!/usr/bin/env bash
set -euo pipefail
arch=$1
case "$arch" in x64|arm64) ;; *) exit 1;; esac
out="$PWD/.nsh/out/linux"
mkdir -p "$out"
for format in deb rpm appimage; do
  nsh package --target linux --format "$format" --out "$out/$format"
done
node scripts/release/common/inspect-binary.mjs linux "$arch" "$out/deb/Dosend/Dosend"
test -x "$out/deb/Dosend/Dosend"
test -f "$out/deb/Dosend/nsh/app.json"
test -f "$out/deb/Dosend/com.dosend.app.desktop"
test -f "$out/deb/Dosend/com.dosend.app.png"
desktop-file-validate "$out/deb/Dosend/com.dosend.app.desktop"
ldd "$out/deb/Dosend/Dosend" | tee "$out/ldd.txt"
if grep -q 'not found' "$out/ldd.txt"; then echo 'Missing shared libraries'; exit 1; fi
shopt -s nullglob
debs=("$out/deb/"*.deb)
rpms=("$out/rpm/"*.rpm)
images=("$out/appimage/"*.AppImage)
[[ ${#debs[@]} == 1 && ${#rpms[@]} == 1 && ${#images[@]} == 1 ]]
deb_arch=$(dpkg-deb -f "${debs[0]}" Architecture)
rpm_arch=$(rpm -qp --qf '%{ARCH}' "${rpms[0]}")
version=$(node -p "require('./nsh.json').version")
package_version=${version/-/~}
[[ "$(dpkg-deb -f "${debs[0]}" Version)" == "$package_version" ]] || { echo 'DEB version mismatch'; exit 1; }
[[ "$(rpm -qp --qf '%{VERSION}' "${rpms[0]}")" == "$package_version" ]] || { echo 'RPM version mismatch'; exit 1; }
case "$arch:$deb_arch:$rpm_arch" in x64:amd64:x86_64|arm64:arm64:aarch64) ;; *) echo 'Package architecture mismatch'; exit 1;; esac
dpkg-deb -f "${debs[0]}" Package Version Depends
rpm -qp --requires "${rpms[0]}"
dpkg-deb -f "${debs[0]}" Depends | grep -q 'libgtk-4-1'
dpkg-deb -f "${debs[0]}" Depends | grep -q 'libwebkitgtk-6.0-4'
rpm -qp --requires "${rpms[0]}" | grep -q 'gtk4'
rpm -qp --requires "${rpms[0]}" | grep -q 'webkitgtk6.0'
dpkg-deb -c "${debs[0]}" | grep 'com.dosend.app.desktop'
rpm -qpl "${rpms[0]}" | grep 'com.dosend.app.desktop'
dpkg-deb -c "${debs[0]}" | grep 'com.dosend.app.png'
rpm -qpl "${rpms[0]}" | grep 'com.dosend.app.png'
test -x "${images[0]}"
mkdir -p "$out/extract-check"
(cd "$out/extract-check" && "${images[0]}" --appimage-extract >/dev/null)
test -f "$out/extract-check/squashfs-root/AppRun"
rm -rf "$out/extract-check"
cp "${debs[0]}" "$out/Dosend.deb"
cp "${rpms[0]}" "$out/Dosend.rpm"
cp "${images[0]}" "$out/Dosend.AppImage"
chmod +x "$out/Dosend.AppImage"
cp scripts/release/linux/README.txt "$out/deb/Dosend/README.txt"
tar -czf "$out/Dosend.tar.gz" -C "$out/deb" Dosend
tar -tzf "$out/Dosend.tar.gz" >/dev/null
printf '{"signing":"unsigned","notarization":"not-applicable","minimumOs":null}\n' > "$out/release-status.json"
