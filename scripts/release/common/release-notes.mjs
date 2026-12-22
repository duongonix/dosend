import fs from "node:fs";

const manifest = JSON.parse(fs.readFileSync(process.argv[2], "utf8"));
const lines = ["## Dosend v" + manifest.version, "", "### Desktop packages", ""];
for (const platform of ["windows", "macos", "linux"]) {
  for (const arch of ["x64", "arm64"]) {
    const packages = manifest.artifacts.filter(a => a.platform === platform && a.arch === arch);
    if (!packages.length) throw new Error("Missing release target");
    lines.push("- " + platform + " " + arch + " — " +
      packages.map(a => a.format).join(", ") + "; " +
      packages[0].signing + ", " + packages[0].notarization);
  }
}
lines.push("", "### Installation", "",
  "Windows: run setup or extract the complete portable ZIP.",
  "macOS: open the DMG and drag Dosend to Applications.",
  "Linux: install the DEB/RPM with your package manager or make the AppImage executable.",
  "", "### Known limitations", "",
  "Unsigned Windows packages may trigger SmartScreen. Ad-hoc or unnotarized macOS builds may be restricted by Gatekeeper.",
  "Linux requires compatible system GTK 4 and WebKitGTK 6 libraries. See the release manifest for signing status.",
  "Verify downloads using SHA256SUMS.txt. Checksums do not authenticate the publisher.", "");
process.stdout.write(lines.join("\n"));
