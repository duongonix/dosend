import fs from "node:fs";

const [version, output] = process.argv.slice(2);
const match = /^(\d+)\.(\d+)\.(\d+)(?:-[0-9A-Za-z.-]+)?$/.exec(version ?? "");
if (!match || !output || match.slice(1, 4).some(n => Number(n) > 65535))
  throw new Error("Invalid Windows version");
const align = n => (n + 3) & ~3;
const wide = s => Buffer.from(s + "\0", "utf16le");
function block(key, value, type, children = []) {
  const name = wide(key);
  const start = align(6 + name.length);
  let length = align(start + value.length);
  const offsets = [];
  for (const child of children) {
    offsets.push(length);
    length = align(length + child.length);
  }
  const result = Buffer.alloc(length);
  result.writeUInt16LE(length, 0);
  result.writeUInt16LE(type === 1 ? value.length / 2 : value.length, 2);
  result.writeUInt16LE(type, 4);
  name.copy(result, 6);
  value.copy(result, start);
  children.forEach((child, i) => child.copy(result, offsets[i]));
  return result;
}
const fixed = Buffer.alloc(52);
const [major, minor, patch] = match.slice(1, 4).map(Number);
const numbers = [0xfeef04bd, 0x10000, (major * 65536 + minor) >>> 0, (patch * 65536) >>> 0,
  (major * 65536 + minor) >>> 0, (patch * 65536) >>> 0, 0x3f, version.includes("-") ? 2 : 0,
  0x40004, 1, 0, 0, 0];
numbers.forEach((n, i) => fixed.writeUInt32LE(n, i * 4));
const strings = {
  CompanyName: "DuongOnix", FileDescription: "Dosend", FileVersion: version,
  InternalName: "Dosend", OriginalFilename: "Dosend.exe", ProductName: "Dosend", ProductVersion: version,
};
const stringTable = block("040904B0", Buffer.alloc(0), 1,
  Object.entries(strings).map(([key, value]) => block(key, wide(value), 1)));
const stringInfo = block("StringFileInfo", Buffer.alloc(0), 1, [stringTable]);
const translation = Buffer.from([0x09, 0x04, 0xb0, 0x04]);
const varInfo = block("VarFileInfo", Buffer.alloc(0), 1, [block("Translation", translation, 0)]);
fs.writeFileSync(output, block("VS_VERSION_INFO", fixed, 0, [stringInfo, varInfo]));
