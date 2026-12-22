import fs from "node:fs";

const [platform, arch, filename, mode] = process.argv.slice(2);
const bytes = fs.readFileSync(filename);
let machine;
if (platform === "windows" && bytes.toString("ascii", 0, 2) === "MZ") {
  const pe = bytes.readUInt32LE(0x3c);
  if (bytes.toString("ascii", pe, pe + 4) !== "PE\0\0") throw new Error("Invalid PE header");
  machine = ({ 0x8664: "x64", 0xaa64: "arm64" })[bytes.readUInt16LE(pe + 4)];
} else if (platform === "linux" && bytes.toString("hex", 0, 4) === "7f454c46" &&
           bytes[4] === 2 && bytes[5] === 1) {
  machine = ({ 62: "x64", 183: "arm64" })[bytes.readUInt16LE(18)];
} else if (platform === "macos" && bytes.readUInt32LE(0) === 0xfeedfacf) {
  machine = ({ 0x01000007: "x64", 0x0100000c: "arm64" })[bytes.readUInt32LE(4)];
}
if (!machine || machine !== arch) throw new Error("Unexpected binary architecture: " + machine);
if (mode === "--imports" && platform === "windows") {
  const pe = bytes.readUInt32LE(0x3c);
  const optional = pe + 24;
  if (bytes.readUInt16LE(optional) !== 0x20b) throw new Error("Expected PE32+");
  const sections = optional + bytes.readUInt16LE(pe + 20);
  const count = bytes.readUInt16LE(pe + 6);
  function offset(rva) {
    for (let i = 0; i < count; i++) {
      const s = sections + i * 40;
      const start = bytes.readUInt32LE(s + 12);
      const length = bytes.readUInt32LE(s + 16);
      if (rva >= start && rva < start + length) return bytes.readUInt32LE(s + 20) + rva - start;
    }
    throw new Error("Invalid PE RVA");
  }
  const imports = bytes.readUInt32LE(optional + 120);
  const names = [];
  if (imports) {
    let descriptor = offset(imports);
    for (let i = 0; i < 4096; i++, descriptor += 20) {
      const nameRva = bytes.readUInt32LE(descriptor + 12);
      if (!nameRva) break;
      const start = offset(nameRva);
      const end = bytes.indexOf(0, start);
      if (end < start) throw new Error("Invalid import name");
      names.push(bytes.toString("ascii", start, end).toLowerCase());
    }
  }
  console.log(JSON.stringify(names));
} else {
  console.log(platform + " " + machine + ": " + filename);
}
