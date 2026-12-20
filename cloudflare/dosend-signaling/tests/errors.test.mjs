import test from "node:test";
import assert from "node:assert/strict";
import { safeError } from "../src/index.mjs";

test("safe diagnostics expose Cloudflare dependency codes without exception text", () => {
  assert.equal(safeError(new Error("database_not_configured")), "database_not_configured");
  assert.equal(safeError(new Error("state_unavailable")), "state_unavailable");
  assert.equal(safeError(new Error("invalid_device_proof")), "invalid_device_proof");
  assert.equal(safeError(new Error("request failed with token=secret")), "signaling_unavailable");
});
