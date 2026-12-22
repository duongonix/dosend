#!/usr/bin/env bash
set -euo pipefail
arch=$1
case "$arch" in
  x64) deb_arch=amd64; rpm_arch=x86_64;;
  arm64) deb_arch=arm64; rpm_arch=aarch64;;
  *) echo 'Unsupported architecture'; exit 1;;
esac
out="$PWD/.nsh/out/linux"
native="$out/native"
mkdir -p "$native"
# NSH 0.7.2 accepts appimage but rejects deb/rpm as CLI format values.
nsh package --target linux --format appimage --out "$native"
node scripts/release/common/inspect-binary.mjs linux "$arch" "$native/Dosend/Dosend"
test -x "$native/Dosend/Dosend"
test -f "$native/Dosend/nsh/app.json"
test -f "$native/Dosend/com.dosend.app.desktop"
test -f "$native/Dosend/com.dosend.app.png"
desktop-file-validate "$native/Dosend/com.dosend.app.desktop"
ldd "$native/Dosend/Dosend" | tee "$out/ldd.txt"
if grep -q 'not found' "$out/ldd.txt"; then echo 'Missing shared libraries'; exit 1; fi

version=$(node -p "require('./nsh.json').version")
package_version=${version/-/~}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root="$work/root"
install -d "$root/usr/lib/com.dosend.app" "$root/usr/bin" \
  "$root/usr/share/applications" "$root/usr/share/icons/hicolor/256x256/apps"
cp -a "$native/Dosend/." "$root/usr/lib/com.dosend.app/"
ln -s /usr/lib/com.dosend.app/Dosend "$root/usr/bin/dosend"
sed -e 's|^Exec=.*|Exec=dosend|' -e 's|^TryExec=.*|TryExec=dosend|' \
  "$native/Dosend/com.dosend.app.desktop" > "$root/usr/share/applications/com.dosend.app.desktop"
install -m 644 "$native/Dosend/com.dosend.app.png" "$root/usr/share/icons/hicolor/256x256/apps/com.dosend.app.png"
desktop-file-validate "$root/usr/share/applications/com.dosend.app.desktop"

deb="$work/deb"
mkdir -p "$deb/DEBIAN"
cp -a "$root/usr" "$deb/"
cat > "$deb/DEBIAN/control" <<EOF
Package: dosend
Version: $package_version
Architecture: $deb_arch
Maintainer: DuongOnix <duongonixx@gmail.com>
Depends: libc6 (>= 2.39), libgcc-s1, libgtk-4-1 (>= 4.14), libwebkitgtk-6.0-4, libpango-1.0-0
Description: Native file sharing application
 Secure desktop file sharing with Dosend.
EOF
dpkg-deb --build --root-owner-group "$deb" "$out/Dosend.deb"

top="$work/rpm"
mkdir -p "$top"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS}
tar -czf "$top/SOURCES/dosend-root.tar.gz" -C "$root" .
cat > "$top/SPECS/dosend.spec" <<EOF
Name: dosend
Version: $package_version
Release: 1
Summary: Native file sharing application
License: LicenseRef-Unknown
Source0: dosend-root.tar.gz
AutoReqProv: no
Requires: glibc >= 2.39, libgcc, gtk4 >= 4.14, webkitgtk6.0, pango

%description
Secure desktop file sharing with Dosend.

%prep

%build

%install
mkdir -p "%{buildroot}"
tar -xzf "%{SOURCE0}" -C "%{buildroot}"

%files
/usr/lib/com.dosend.app
/usr/bin/dosend
/usr/share/applications/com.dosend.app.desktop
/usr/share/icons/hicolor/256x256/apps/com.dosend.app.png
EOF
rpmbuild -bb --target "$rpm_arch" --define "_topdir $top" \
  --define "_build_id_links none" --define "debug_package %{nil}" \
  --define "__os_install_post %{nil}" "$top/SPECS/dosend.spec"
shopt -s nullglob
rpms=("$top/RPMS/$rpm_arch/"*.rpm)
images=("$native/"*.AppImage)
[[ ${#rpms[@]} == 1 && ${#images[@]} == 1 ]]
cp "${rpms[0]}" "$out/Dosend.rpm"
cp "${images[0]}" "$out/Dosend.AppImage"
chmod +x "$out/Dosend.AppImage"
[[ "$(dpkg-deb -f "$out/Dosend.deb" Architecture)" == "$deb_arch" ]]
[[ "$(dpkg-deb -f "$out/Dosend.deb" Version)" == "$package_version" ]]
[[ "$(rpm -qp --qf '%{ARCH}' "$out/Dosend.rpm")" == "$rpm_arch" ]]
[[ "$(rpm -qp --qf '%{VERSION}' "$out/Dosend.rpm")" == "$package_version" ]]
dpkg-deb -f "$out/Dosend.deb" Package Version Depends
rpm -qp --requires "$out/Dosend.rpm"
dpkg-deb -c "$out/Dosend.deb" | grep 'com.dosend.app.desktop'
rpm -qpl "$out/Dosend.rpm" | grep 'com.dosend.app.desktop'
mkdir "$work/extract"
(cd "$work/extract" && "$out/Dosend.AppImage" --appimage-extract >/dev/null)
test -f "$work/extract/squashfs-root/AppRun"
cp scripts/release/linux/README.txt "$native/Dosend/README.txt"
tar -czf "$out/Dosend.tar.gz" -C "$native" Dosend
tar -tzf "$out/Dosend.tar.gz" >/dev/null
printf '{"signing":"unsigned","notarization":"not-applicable","minimumOs":null}\n' > "$out/release-status.json"
