import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import * as data from "../src/d1.mjs";

function environment() {
  const sqlite = new DatabaseSync(":memory:");
  sqlite.exec(readFileSync(new URL("../migrations/0001_cloudflare_only.sql", import.meta.url), "utf8"));
  const DB = {
    prepare(sql) { return statement(sqlite, sql); },
    batch(statements) {
      sqlite.exec("BEGIN");
      try {
        const results = statements.map((item) => item.run());
        sqlite.exec("COMMIT");
        return results;
      } catch (error) {
        sqlite.exec("ROLLBACK");
        throw error;
      }
    },
  };
  return { DB, sqlite };
}

function statement(sqlite, sql, values = []) {
  return {
    bind(...next) { return statement(sqlite, sql, next); },
    first() { return sqlite.prepare(sql).get(...values) ?? null; },
    all() { return { results: sqlite.prepare(sql).all(...values) }; },
    run() {
      const result = sqlite.prepare(sql).run(...values);
      return { meta: { changes: Number(result.changes) } };
    },
  };
}

const id = (tail) => `a1000000-0000-4000-8000-${tail.padStart(12, "0")}`;

async function addDevice(env, uid, deviceId) {
  return data.claimDevice(env, {
    uid, publicKey: `key-${uid}`, keyHash: `h-${uid}`, fingerprint: `f-${uid}`, deviceId,
  });
}

test("device ownership and public IDs are unique and idempotent", async () => {
  const env = environment();
  const first = await addDevice(env, id("1"), "ABCD1234");
  assert.equal(first.created, true);
  assert.equal((await addDevice(env, id("1"), "ZZZZ9999")).device.deviceId, "ABCD1234");
  assert.equal((await addDevice(env, id("1"), "ABCD1234")).error, undefined);
  assert.equal((await data.claimDevice(env, {
    uid: id("1"), publicKey: "replacement", keyHash: "other-hash", fingerprint: "other-fp", deviceId: "EFGH5678",
  })).error, "identity_conflict");
  assert.equal((await addDevice(env, id("2"), "ABCD1234")).error, "device_id_collision");
  assert.equal((await addDevice(env, id("2"), "EFGH5678")).device.uid, id("2"));
});

test("opaque auth sessions expire and can be revoked", async () => {
  const env = environment();
  const uid = id("10");
  await addDevice(env, uid, "ABCD1234");
  await data.issueSession(env, uid, "digest", 2000);
  assert.equal(await data.validateSession(env, uid, "digest", 1500), 2000);
  assert.equal(await data.validateSession(env, uid, "digest", 2000), null);
  await data.issueSession(env, uid, "live", 3000);
  await data.revokeDeviceSessions(env, uid, 2500);
  assert.equal(await data.validateSession(env, uid, "live", 2600), null);
});

test("friend acceptance writes reciprocal rows atomically; blocking removes both", async () => {
  const env = environment();
  const a = id("20");
  const b = id("21");
  await addDevice(env, a, "ABCD1234");
  await addDevice(env, b, "EFGH5678");
  const requestId = id("22");
  const created = await data.createFriendRequest(env, requestId, a, b, Date.now() + 60000);
  assert.equal(created.duplicate, false);
  assert.equal(await data.friendshipAllowed(env, a, b), false);
  const accepted = await data.decideFriendRequest(env, requestId, b, true);
  assert.equal(accepted.request.state, "accepted");
  assert.equal(await data.friendshipAllowed(env, a, b), true);
  await data.blockDevice(env, a, b, true);
  assert.equal(await data.friendshipAllowed(env, a, b), false);
  assert.deepEqual(await data.listFriends(env, a), []);
});

test("event retry is idempotent and acknowledgement removes it from pending delivery", async () => {
  const env = environment();
  const receiver = id("30");
  await addDevice(env, receiver, "ABCD1234");
  const event = { eventId: id("31"), type: "friend_request", expiresAt: Date.now() + 60000 };
  assert.deepEqual(await data.enqueueEvent(env, receiver, event), { queued: true });
  assert.deepEqual(await data.enqueueEvent(env, receiver, event), { queued: true, duplicate: true });
  assert.equal((await data.pendingEvents(env, receiver)).length, 1);
  await data.acknowledgeEvent(env, receiver, event.eventId);
  assert.equal((await data.pendingEvents(env, receiver)).length, 0);
});
