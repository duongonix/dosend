import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import * as fs from "node:fs";
import path from "node:path";

const [platform, arch, version, input, output] = process.argv.slice(2);
const architectures = {
  windows: ["x64", "arm64"], macos: ["x64", "arm64"],
  linux: ["x64", "arm64"], android: ["multi"],
};
if (!architectures[platform]?.includes(arch) ||
    !/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(version ?? "") || !input || !output) {
  throw new Error("Usage: stage.mjs <platform> <arch> <version> <input> <output>");
}
fs.mkdirSync(output, { recursive: true });
const artifacts = [];
const prefix = `Dosend-v${version}-${platform}`;

function requireFile(file) {
  if (!fs.statSync(file).isFile() || fs.statSync(file).size === 0) {
    throw new Error(`Missing or empty file: ${file}`);
  }
  return file;
}

function verifyMachine(file) {
  const fd = fs.openSync(requireFile(file), "r");
  const head = Buffer.alloc(4096);
  try { fs.readSync(fd, head, 0, head.length, 0); } finally { fs.closeSync(fd); }
  let machine;
  if (platform === "windows" && head.toString("ascii", 0, 2) === "MZ") {
    const offset = head.readUInt32LE(0x3c);
    if (offset + 6 <= head.length && head.toString("ascii", offset, offset + 4) === "PE\0\0")
      machine = ({ 0x8664: "x64", 0xaa64: "arm64" })[head.readUInt16LE(offset + 4)];
  } else if (platform === "linux" && head.toString("hex", 0, 4) === "7f454c46" && head[4] === 2 && head[5] === 1) {
    machine = ({ 62: "x64", 183: "arm64" })[head.readUInt16LE(18)];
  } else if (platform === "macos" && head.readUInt32LE(0) === 0xfeedfacf) {
    machine = ({ 0x01000007: "x64", 0x0100000c: "arm64" })[head.readUInt32LE(4)];
  }
  if (machine !== arch) throw new Error(`Unexpected ${platform} architecture: ${machine ?? "unknown"}`);
}

function zipEntries(file) {
  const bytes = fs.readFileSync(requireFile(file));
  let end = -1;
  for (let i = bytes.length - 22; i >= Math.max(0, bytes.length - 65557); i--) {
    if (bytes.readUInt32LE(i) === 0x06054b50) { end = i; break; }
  }
  if (end < 0) throw new Error("Invalid ZIP archive");
  const count = bytes.readUInt16LE(end + 10);
  let cursor = bytes.readUInt32LE(end + 16);
  const entries = [];
  for (let i = 0; i < count; i++) {
    if (bytes.readUInt32LE(cursor) !== 0x02014b50) throw new Error("Invalid ZIP directory");
    const size = bytes.readUInt16LE(cursor + 28);
    entries.push(bytes.toString("utf8", cursor + 46, cursor + 46 + size));
    cursor += 46 + size + bytes.readUInt16LE(cursor + 30) + bytes.readUInt16LE(cursor + 32);
  }
  return entries;
}

function add(source, suffix, signing) {
  const filename = `${prefix}-${suffix}`;
  const dest = path.join(output, filename);
  fs.copyFileSync(requireFile(source), dest);
  artifacts.push({ filename, platform, arch: platform === "android" ? suffix.split(".")[0] : arch,
    format: suffix.endsWith(".tar.gz") ? "tar.gz" : suffix.split(".").at(-1), signing, size: fs.statSync(dest).size,
    sha256: createHash("sha256").update(fs.readFileSync(dest)).digest("hex") });
}

if (platform === "windows") {
  verifyMachine(path.join(input, "Dosend", "Dosend.exe"));
  const zip = path.join(input, "Dosend.zip");
  if (!zipEntries(zip).some(e => e.endsWith("Dosend.exe"))) throw new Error("Missing executable in ZIP");
  add(zip, `${arch}.zip`, "unsigned");
  const setup = path.join(input, "Dosend-setup.exe");
  if (fs.existsSync(setup)) add(setup, `${arch}.exe`, "unsigned");
} else if (platform === "linux") {
  verifyMachine(path.join(input, "Dosend", "Dosend"));
  const debs = fs.readdirSync(input).filter(f => f.endsWith(".deb"));
  if (debs.length !== 1) throw new Error("Expected one Debian package");
  add(path.join(input, debs[0]), `${arch}.deb`, "unsigned");
  add(path.join(input, "Dosend.tar.gz"), `${arch}.tar.gz`, "unsigned");
} else if (platform === "macos") {
  const app = path.join(input, "Dosend.app");
  verifyMachine(path.join(app, "Contents", "MacOS", "Dosend"));
  execFileSync("codesign", ["--verify", "--deep", "--strict", app], { stdio: "inherit" });
  const archive = path.join(output, "temporary.zip");
  execFileSync("ditto", ["-c", "-k", "--keepParent", app, archive]);
  add(archive, `${arch}.zip`, "ad-hoc");
  fs.unlinkSync(archive);
} else {
  for (const [folder, abi, extension] of [
    ["arm64", "arm64-v8a", "apk"], ["armv7", "armeabi-v7a", "apk"],
    ["universal", "arm64-v8a", "apk"], ["bundle", "arm64-v8a", "aab"],
  ]) {
    const dir = path.join(input, folder);
    const files = fs.readdirSync(dir).filter(f => f.endsWith(`.${extension}`));
    if (files.length !== 1) throw new Error(`Expected one ${extension} in ${dir}`);
    const file = path.join(dir, files[0]);
    const entries = zipEntries(file);
    if (!entries.some(e => e.endsWith(`lib/${abi}/libnsh.so`))) throw new Error(`Missing ${abi} native library`);
    if ((folder === "universal" || folder === "bundle") &&
        !entries.some(e => e.endsWith("lib/armeabi-v7a/libnsh.so"))) throw new Error("Missing ARMv7 library");
    add(file, `${folder}.${extension}`, "release-keystore");
  }
}
fs.writeFileSync(path.join(output, `part-${platform}-${arch}.json`), JSON.stringify(artifacts, null, 2));
