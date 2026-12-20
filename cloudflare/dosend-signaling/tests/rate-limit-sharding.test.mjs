import assert from "node:assert/strict";
import test from "node:test";
import worker from "../src/index.mjs";

test("public API rate limits are partitioned by edge-provided client IP", async () => {
  const names = [];
  const env = {
    DB: {},
    STATE: {
      idFromName(name) { names.push(name); return name; },
      get(name) {
        return {
          async fetch() {
            return Response.json({ allowed: true });
          },
        };
      },
    },
  };
  for (const ip of ["198.51.100.10", "198.51.100.11", "198.51.100.10"]) {
    const response = await worker.fetch(new Request("https://worker.invalid/unknown", {
      headers: { "cf-connecting-ip": ip },
    }), env);
    assert.equal(response.status, 404);
  }
  assert.deepEqual(names, [
    "rate:ip:198.51.100.10",
    "rate:ip:198.51.100.11",
    "rate:ip:198.51.100.10",
  ]);
});
