import fs from "node:fs";
import path from "node:path";
import { createHash } from "node:crypto";

const [platform, arch, version, input, output] = process.argv.slice(2);
const formats = {
  windows: [["Dosend-setup.exe", "setup.exe"], ["Dosend.zip", "portable.zip"]],
  macos: [["Dosend.dmg", "dmg"], ["Dosend.zip", "zip"], ["Dosend-update.tar.gz", "update.tar.gz"]],
  linux: [["Dosend.deb", "deb"], ["Dosend.rpm", "rpm"],
    ["Dosend.AppImage", "AppImage"], ["Dosend.tar.gz", "tar.gz"]],
};
if (!formats[platform] || !["x64", "arm64"].includes(arch) ||
    !/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/.test(version ?? "") || !input || !output)
  throw new Error("Usage: stage.mjs <platform> <arch> <version> <input> <output>");
const status = JSON.parse(fs.readFileSync(path.join(input, "release-status.json"), "utf8"));
const allowed = {
  windows: ["unsigned", "authenticode"], macos: ["ad-hoc", "developer-id"], linux: ["unsigned"],
};
if (!allowed[platform].includes(status.signing) ||
    !["not-applicable", "not-notarized", "notarized"].includes(status.notarization) ||
    (status.notarization === "notarized" && status.signing !== "developer-id"))
  throw new Error("Invalid package signing status");
const signatures = { exe: "4d5a", zip: "504b0304", deb: "213c617263683e0a",
  rpm: "edabeedb", "tar.gz": "1f8b", AppImage: "7f454c46" };
fs.mkdirSync(output, { recursive: true });
const artifacts = [];
for (const [source, suffix] of formats[platform]) {
  const file = path.join(input, source);
  const size = fs.statSync(file).size;
  if (!size) throw new Error("Empty package: " + file);
  const fd = fs.openSync(file, "r");
  const header = Buffer.alloc(16);
  try {
    fs.readSync(fd, header, 0, header.length, 0);
    if (suffix === "dmg") {
      const trailer = Buffer.alloc(4);
      fs.readSync(fd, trailer, 0, 4, size - 512);
      if (trailer.toString("ascii") !== "koly") throw new Error("Invalid DMG");
    } else {
      const magic = signatures[suffix === "setup.exe" ? "exe" : suffix === "portable.zip" ? "zip" : suffix === "update.tar.gz" ? "tar.gz" : suffix];
      if (!header.toString("hex").startsWith(magic)) throw new Error("Invalid " + suffix);
      if (suffix === "AppImage" && !header.subarray(8, 11).equals(Buffer.from([0x41, 0x49, 2])))
        throw new Error("Invalid AppImage type");
    }
  } finally { fs.closeSync(fd); }
  const filename = "Dosend-v" + version + "-" + platform + "-" + arch +
    (suffix === "setup.exe" || suffix === "portable.zip" ? "-" : ".") + suffix;
  const destination = path.join(output, filename);
  fs.copyFileSync(file, destination);
  const hash = createHash("sha256");
  const stream = fs.openSync(destination, "r");
  const chunk = Buffer.alloc(1024 * 1024);
  try {
    let count;
    while ((count = fs.readSync(stream, chunk)) > 0) hash.update(chunk.subarray(0, count));
  } finally { fs.closeSync(stream); }
  artifacts.push({ filename, platform, arch, format: suffix.split(".").at(-1) === "gz" ? "tar.gz" : suffix.split(".").at(-1),
    size, sha256: hash.digest("hex"), signing: status.signing,
    notarization: status.notarization, minimumOs: status.minimumOs ?? null });
}
fs.writeFileSync(path.join(output, "part-" + platform + "-" + arch + ".json"),
  JSON.stringify(artifacts, null, 2) + "\n");
console.log(artifacts.map(a => a.filename + " (" + a.size + " bytes, " + a.signing + ")").join("\n"));
if (process.env.GITHUB_STEP_SUMMARY) {
  const rows = artifacts.map(a =>
    "| " + a.filename + " | " + a.size + " | " + a.signing + " | " + a.notarization + " |");
  fs.appendFileSync(process.env.GITHUB_STEP_SUMMARY,
    "\n### " + platform + " " + arch + " validated packages\n\n" +
    "| Artifact | Bytes | Signing | Notarization |\n| --- | ---: | --- | --- |\n" +
    rows.join("\n") + "\n");
}
