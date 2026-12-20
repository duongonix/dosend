import test from "node:test";
import assert from "node:assert/strict";
import { allowedWebOrigin, corsHeaders } from "../src/origins.mjs";

test("web origins require exact configured origin matches", () => {
  const env = { DOSEND_WEB_ORIGINS: "https://dosend.duongonixx.workers.dev,http://localhost:5173" };
  const request = (origin) => new Request("https://signal.example.test/v1/inbox/ticket", { headers: { origin } });
  assert.equal(allowedWebOrigin(request("https://dosend.duongonixx.workers.dev"), env), "https://dosend.duongonixx.workers.dev");
  assert.equal(allowedWebOrigin(request("http://localhost:5173"), env), "http://localhost:5173");
  assert.equal(allowedWebOrigin(request("https://dosend.duongonixx.workers.dev.attacker.test"), env), null);
  assert.equal(allowedWebOrigin(request("null"), env), null);
  assert.equal(allowedWebOrigin(new Request("https://signal.example.test/v1/inbox/ticket"), env), null);
  assert.deepEqual(corsHeaders(request("https://unknown.example.test"), env), {});
});
