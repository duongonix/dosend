import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";

function run(...args) {
  return spawnSync(process.execPath, args, { encoding: "utf8" });
}
test("release tags follow SemVer", () => {
  const script = "scripts/release/common/validate-version.mjs";
  for (const tag of ["v0.1.0", "v1.1.0-beta.1", "v1.1.0-rc.1"])
    assert.equal(run(script, tag).status, 0);
  for (const tag of ["v01.0.0", "v1.0", "v1.0.0-01", "v1.0.0-"])
    assert.notEqual(run(script, tag).status, 0);
});
test("collect requires every target and rejects modified packages", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "dosend-release-test-"));
  try {
    const parts = path.join(root, "parts"), final = path.join(root, "final");
    fs.mkdirSync(parts);
    const formats = {
      windows: ["Dosend-setup.exe", "Dosend.zip"],
      macos: ["Dosend.dmg", "Dosend.zip"],
      linux: ["Dosend.deb", "Dosend.rpm", "Dosend.AppImage", "Dosend.tar.gz"],
    };
    const headers = {
      "Dosend-setup.exe": "4d5a", "Dosend.zip": "504b0304", "Dosend.deb": "213c617263683e0a",
      "Dosend.rpm": "edabeedb", "Dosend.AppImage": "7f454c4600000000414902", "Dosend.tar.gz": "1f8b",
    };
    for (const [platform, files] of Object.entries(formats)) {
      for (const arch of ["x64", "arm64"]) {
        const input = path.join(root, platform + "-" + arch);
        fs.mkdirSync(input);
        for (const file of files) {
          const bytes = file.endsWith(".dmg") ? Buffer.alloc(1024) :
            Buffer.concat([Buffer.from(headers[file], "hex"), Buffer.alloc(1024)]);
          if (file.endsWith(".dmg")) bytes.write("koly", bytes.length - 512);
          fs.writeFileSync(path.join(input, file), bytes);
        }
        fs.writeFileSync(path.join(input, "release-status.json"), JSON.stringify({
          signing: platform === "macos" ? "ad-hoc" : "unsigned",
          notarization: platform === "macos" ? "not-notarized" : "not-applicable", minimumOs: null,
        }));
        const result = run("scripts/release/stage.mjs", platform, arch, "0.1.0", input, parts);
        assert.equal(result.status, 0, result.stderr);
      }
    }
    const collect = () => run("scripts/release/collect.mjs", "0.1.0", "a".repeat(40), parts, final);
    assert.equal(collect().status, 0);
    const manifest = JSON.parse(fs.readFileSync(path.join(final, "release-manifest.json")));
    assert.equal(manifest.artifacts.length, 16);
    const notes = run("scripts/release/common/release-notes.mjs", path.join(final, "release-manifest.json"));
    assert.equal(notes.status, 0, notes.stderr);
    assert.match(notes.stdout, /windows arm64/);
    fs.appendFileSync(path.join(parts, manifest.artifacts[0].filename), "corrupt");
    assert.notEqual(collect().status, 0);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});
