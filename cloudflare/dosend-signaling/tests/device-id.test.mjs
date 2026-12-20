import test from "node:test";
import assert from "node:assert/strict";
import { displayDeviceId, generateDeviceId, isDeviceId, normalizeDeviceId } from "../src/device-id.mjs";

test("worker generates eight-character Crockford IDs and formats them for display", () => {
  const compact = generateDeviceId();
  assert.equal(compact.length, 8);
  assert.equal(isDeviceId(compact), true);
  assert.equal(displayDeviceId(compact), `${compact.slice(0, 4)}-${compact.slice(4)}`);
});

test("Device ID input accepts case and optional display hyphen but excludes ambiguous glyphs", () => {
  assert.equal(normalizeDeviceId("abce-f234"), "ABCEF234");
  assert.equal(displayDeviceId("ABCEF234"), "ABCE-F234");
  assert.equal(normalizeDeviceId("ABCI-F234"), null);
  assert.equal(normalizeDeviceId("ABCDE"), null);
});

test("generated identifiers are not constant across registrations", () => {
  const ids = new Set(Array.from({ length: 128 }, generateDeviceId));
  assert.ok(ids.size > 120);
});
