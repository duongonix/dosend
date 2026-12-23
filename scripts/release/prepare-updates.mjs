import fs from "node:fs";
import path from "node:path";
import { createHash, createPublicKey, verify } from "node:crypto";

const [mode, version, directory] = process.argv.slice(2);
if (!["prepare", "verify"].includes(mode) || !/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/.test(version ?? "") || !directory)
  throw new Error("Usage: prepare-updates.mjs <prepare|verify> <version> <directory>");

const targets = [
  ["windows", "x64", "x86_64", "portable.zip", "zip"],
  ["windows", "arm64", "aarch64", "portable.zip", "zip"],
  ["macos", "x64", "x86_64", "update.tar.gz", "tar.gz"],
  ["macos", "arm64", "aarch64", "update.tar.gz", "tar.gz"],
  ["linux", "x64", "x86_64", "tar.gz", "tar.gz"],
  ["linux", "arm64", "aarch64", "tar.gz", "tar.gz"],
];
const filename = (os, arch, ext) => `Dosend-${version}-${os}-${arch}.${ext}`;
if (mode === "prepare") {
  for (const [os, arch, rustArch, source, ext] of targets) {
    const separator = source === "portable.zip" ? "-" : ".";
    const original = `Dosend-v${version}-${os}-${arch}${separator}${source}`;
    fs.copyFileSync(path.join(directory, original), path.join(directory, filename(os, rustArch, ext)),
      fs.constants.COPYFILE_EXCL);
  }
} else {
  const manifestBytes = fs.readFileSync(path.join(directory, "latest.json"));
  const manifest = JSON.parse(manifestBytes);
  const config = JSON.parse(fs.readFileSync("nsh.json", "utf8"));
  const raw = Buffer.from(config.updater.publicKey, "base64");
  const key = createPublicKey({ key: Buffer.concat([Buffer.from("302a300506032b6570032100", "hex"), raw]), format: "der", type: "spki" });
  const signature = Buffer.from(fs.readFileSync(path.join(directory, "latest.json.sig"), "utf8").trim(), "base64");
  if (!verify(null, Buffer.concat([Buffer.from("nsh-updater-manifest\0"), manifestBytes]), key, signature))
    throw new Error("Update signing key does not match nsh.json");
  if (manifest.id !== config.id || manifest.version !== version) throw new Error("Update identity mismatch");
  for (const [os, , arch, , ext] of targets) {
    const name = filename(os, arch, ext);
    const asset = manifest.platforms[`${os}-${arch}`];
    const file = path.join(directory, name);
    const fd = fs.openSync(file, "r");
    const digest = createHash("sha256");
    const buffer = Buffer.alloc(1024 * 1024);
    try {
      let count;
      while ((count = fs.readSync(fd, buffer)) > 0) digest.update(buffer.subarray(0, count));
    } finally { fs.closeSync(fd); }
    if (!asset || asset.url !== name || asset.sha256 !== digest.digest("hex") || asset.size !== fs.statSync(file).size)
      throw new Error("Invalid update asset: " + name);
  }
}
