import fs from "node:fs";

const [tag, mode] = process.argv.slice(2);
const number = "(?:0|[1-9][0-9]*)";
const identifier = "(?:0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*)";
const semver = new RegExp("^v" + number + "\\." + number + "\\." + number +
  "(?:-" + identifier + "(?:\\." + identifier + ")*)?$");
if (!semver.test(tag ?? "")) throw new Error("Expected a SemVer tag such as v0.1.0 or v1.1.0-rc.1");
if (mode === "--project") {
  const cargo = fs.readFileSync("Cargo.toml", "utf8").split(/\r?\n\[workspace\]/)[0];
  const version = cargo.match(/^version\s*=\s*"([^"]+)"/m)?.[1];
  const nsh = JSON.parse(fs.readFileSync("nsh.json", "utf8")).version;
  if (version !== tag.slice(1) || nsh !== version)
    throw new Error("Release tag, Cargo.toml and nsh.json versions must match");
  if (version.split("-")[0].split(".").some(n => Number(n) > 65535))
    throw new Error("Version exceeds Windows version metadata limits");
}
