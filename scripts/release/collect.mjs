import { createHash } from "node:crypto";
import * as fs from "node:fs";
import path from "node:path";

const [version, commit, input, output] = process.argv.slice(2);
if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(version ?? "") ||
    !/^[0-9a-f]{40}$/.test(commit ?? "") || !input || !output) {
  throw new Error("Usage: collect.mjs <version> <commit> <input> <output>");
}
const required = ["windows-x64", "windows-arm64", "macos-x64", "macos-arm64",
  "linux-x64", "linux-arm64", "android-multi"];
const artifacts = [];
fs.mkdirSync(output, { recursive: true });
for (const target of required) {
  const part = JSON.parse(fs.readFileSync(path.join(input, `part-${target}.json`), "utf8"));
  if (!Array.isArray(part) || !part.length) throw new Error(`Empty target: ${target}`);
  for (const item of part) {
    if (path.basename(item.filename) !== item.filename ||
        artifacts.some(a => a.filename === item.filename)) throw new Error("Invalid filename");
    const source = path.join(input, item.filename);
    const bytes = fs.readFileSync(source);
    const hash = createHash("sha256").update(bytes).digest("hex");
    if (bytes.length !== item.size || hash !== item.sha256) throw new Error("Artifact integrity mismatch");
    fs.copyFileSync(source, path.join(output, item.filename));
    artifacts.push(item);
  }
}
artifacts.sort((a, b) => a.filename.localeCompare(b.filename));
fs.writeFileSync(path.join(output, "SHA256SUMS.txt"),
  artifacts.map(a => `${a.sha256}  ${a.filename}\n`).join(""));
fs.writeFileSync(path.join(output, "release-manifest.json"), JSON.stringify({
  version, commit, channel: version.includes("-") ? "prerelease" : "stable", artifacts,
}, null, 2) + "\n");
