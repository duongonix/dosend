import fs from "node:fs";
import path from "node:path";
import { createHash } from "node:crypto";

const [version, commit, input, output] = process.argv.slice(2);
if (!/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/.test(version ?? "") ||
    !/^[0-9a-f]{40}$/.test(commit ?? "") || !input || !output)
  throw new Error("Usage: collect.mjs <version> <commit> <input> <output>");
const required = {
  "windows-x64": ["setup.exe", "portable.zip"], "windows-arm64": ["setup.exe", "portable.zip"],
  "macos-x64": ["dmg", "zip", "update.tar.gz"], "macos-arm64": ["dmg", "zip", "update.tar.gz"],
  "linux-x64": ["deb", "rpm", "AppImage", "tar.gz"],
  "linux-arm64": ["deb", "rpm", "AppImage", "tar.gz"],
};
fs.mkdirSync(output, { recursive: true });
const artifacts = [];
for (const [target, formats] of Object.entries(required)) {
  const part = JSON.parse(fs.readFileSync(path.join(input, "part-" + target + ".json"), "utf8"));
  if (!Array.isArray(part) || part.length !== formats.length) throw new Error("Incomplete " + target);
  const [platform, arch] = target.split("-");
  for (const suffix of formats) {
    const filename = "Dosend-v" + version + "-" + target +
      (suffix === "setup.exe" || suffix === "portable.zip" ? "-" : ".") + suffix;
    const item = part.find(a => a.filename === filename && a.platform === platform && a.arch === arch);
    if (!item) throw new Error("Missing " + filename);
    const file = path.join(input, filename);
    const hash = createHash("sha256");
    const fd = fs.openSync(file, "r");
    const chunk = Buffer.alloc(1024 * 1024);
    try {
      let count;
      while ((count = fs.readSync(fd, chunk)) > 0) hash.update(chunk.subarray(0, count));
    } finally { fs.closeSync(fd); }
    if (fs.statSync(file).size !== item.size || hash.digest("hex") !== item.sha256)
      throw new Error("Integrity mismatch: " + filename);
    fs.copyFileSync(file, path.join(output, filename));
    artifacts.push(item);
  }
}
artifacts.sort((a, b) => a.filename.localeCompare(b.filename));
fs.writeFileSync(path.join(output, "SHA256SUMS.txt"),
  artifacts.map(a => a.sha256 + "  " + a.filename + "\n").join(""));
fs.writeFileSync(path.join(output, "release-manifest.json"), JSON.stringify({
  version, commit, channel: version.includes("-") ? "prerelease" : "stable", artifacts,
}, null, 2) + "\n");
