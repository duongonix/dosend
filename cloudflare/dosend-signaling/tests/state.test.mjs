import test from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { SignalingState } from "../src/state.mjs";

function createState() {
  const database = new DatabaseSync(":memory:");
  const sql = {
    exec(query, ...params) {
      const compoundTerms = (query.match(/\bUNION(?:\s+ALL)?\s+SELECT/giu) ?? []).length + 1;
      if (compoundTerms > 5) throw new Error("too many terms in compound SELECT: SQLITE_ERROR");
      const statement = database.prepare(query);
      if (/^\s*(SELECT|WITH)\b/iu.test(query)) return { toArray: () => statement.all(...params) };
      if (params.length) statement.run(...params);
      else database.exec(query);
      return { toArray: () => [] };
    },
  };
  let alarm = null;
  const storage = {
    sql,
    async getAlarm() { return alarm; },
    async setAlarm(value) { alarm = value; },
    get alarm() { return alarm; },
  };
  const ctx = { storage, async blockConcurrencyWhile(callback) { await callback(); } };
  return new SignalingState(ctx, {});
}

test("temporary challenges, replay nonces, and rate counters schedule cleanup", async () => {
  const originalNow = Date.now;
  const now = originalNow();
  Date.now = () => now;
  try {
    const state = createState();
    const expiresAt = now + 60000;
    const challenge = await call(state, "/internal/challenge", {
      uid: "70000000-0000-4000-8000-000000000001",
      authUid: "auth-temporary",
      publicKey: "public-key",
      keyHash: "a".repeat(64),
      certificateFingerprint: "b".repeat(64),
      nonce: "challenge-once",
      expiresAt,
      mode: "claim",
    });
    assert.equal(challenge.ok, true);
    assert.equal(state.ctx.storage.alarm, expiresAt + 1000);

    const nonceExpiry = now + 30000;
    assert.equal((await call(state, "/internal/replay", { nonce: "request-once", expiresAt: nonceExpiry })).ok, true);
    assert.equal(state.ctx.storage.alarm, nonceExpiry + 1000);
    assert.equal((await call(state, "/internal/rate", { key: "auth-temporary", limit: 20, windowMs: 60000 })).allowed, true);
    assert.equal(state.ctx.storage.alarm, nonceExpiry + 1000);

    Date.now = () => now + 65000;
    await state.alarm();
    assert.equal(state.ctx.storage.sql.exec("SELECT COUNT(*) AS count FROM challenges").toArray()[0].count, 0);
    assert.equal(state.ctx.storage.sql.exec("SELECT COUNT(*) AS count FROM replay").toArray()[0].count, 0);
    assert.equal(state.ctx.storage.sql.exec("SELECT COUNT(*) AS count FROM counters").toArray()[0].count, 1);
    assert.ok(state.ctx.storage.alarm > now + 60 * 60 * 1000);
  } finally {
    Date.now = originalNow;
  }
});

test("browser inbox tickets are hashed, short-lived, and consumed once", async () => {
  const originalNow = Date.now;
  const now = originalNow();
  Date.now = () => now;
  try {
    const state = createState();
    const ticketHash = "a".repeat(64);
    const uid = "71000000-0000-4000-8000-000000000001";
    const sessionExpiresAt = now + 7 * 86400000;
    assert.deepEqual(await call(state, "/internal/inbox/ticket/issue", {
      uid, ticketHash, expiresAt: now + 30000, sessionExpiresAt,
    }), { ok: true });
    assert.equal(state.ctx.storage.alarm, now + 31000);
    assert.deepEqual(await call(state, "/internal/inbox/ticket/consume", { ticketHash }), {
      ok: true, uid, expiresAt: now + 30000, sessionExpiresAt,
    });
    assert.equal((await call(state, "/internal/inbox/ticket/consume", { ticketHash })).error, "invalid_ticket");
    assert.equal((await call(state, "/internal/inbox/ticket/issue", {
      uid, ticketHash: "b".repeat(64), expiresAt: now + 30001, sessionExpiresAt,
    })).error, "invalid_ticket");
    assert.equal((await call(state, "/internal/inbox/ticket/issue", {
      uid, ticketHash: "c".repeat(64), expiresAt: now + 30000, sessionExpiresAt: now + 10000,
    })).error, "invalid_ticket");
  } finally {
    Date.now = originalNow;
  }
});

async function call(state, path, value) {
  const response = await state.fetch(new Request(`https://state${path}`, {
    method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(value),
  }));
  return response.json();
}

test("registered public IDs stay unique and lookup never exposes a global index", async () => {
  const state = createState();
  const first = await call(state, "/internal/device/register", {
    uid: "10000000-0000-4000-8000-000000000001", authUid: "auth-a", publicKey: "key-a", keyHash: "a".repeat(64), certificateFingerprint: "c".repeat(64), candidateDeviceId: "ABCD1234",
  });
  assert.equal(first.ok, true);
  assert.equal(first.registration.device_id, "ABCD1234");
  const collision = await call(state, "/internal/device/register", {
    uid: "10000000-0000-4000-8000-000000000002", authUid: "auth-b", publicKey: "key-b", keyHash: "b".repeat(64), certificateFingerprint: "d".repeat(64), candidateDeviceId: "ABCD1234",
  });
  assert.equal(collision.error, "device_id_collision");
  assert.deepEqual(await call(state, "/internal/device-id/lookup", { deviceId: "ABCD1234" }), {
    ok: true, uid: "10000000-0000-4000-8000-000000000001",
  });
});

test("friendship requires reciprocal accepted requests and blocking revokes it", async () => {
  const state = createState();
  const requesterUid = "20000000-0000-4000-8000-000000000001";
  const recipientUid = "20000000-0000-4000-8000-000000000002";
  const now = Date.now();
  const requestId = "30000000-0000-4000-8000-000000000001";
  const created = await call(state, "/internal/friend/request", { id: requestId, requesterUid, recipientUid, expiresAt: now + 60000 });
  assert.equal(created.request.state, "pending");
  assert.equal((await call(state, "/internal/friend/allowed", { uid: requesterUid, friendUid: recipientUid })).allowed, false);
  const accepted = await call(state, "/internal/friend/decision", { id: requestId, actorUid: recipientUid, accepted: true });
  assert.equal(accepted.request.state, "accepted");
  assert.equal((await call(state, "/internal/friend/allowed", { uid: requesterUid, friendUid: recipientUid })).allowed, true);
  const blocked = await call(state, "/internal/friend/block", { uid: requesterUid, blockedUid: recipientUid, blocked: true });
  assert.deepEqual(blocked.cancelledRequests, []);
  assert.equal((await call(state, "/internal/friend/allowed", { uid: requesterUid, friendUid: recipientUid })).allowed, false);
});

test("blocking cancels pending requests and rejects future friend requests", async () => {
  const state = createState();
  const ownerUid = "40000000-0000-4000-8000-000000000001";
  const peerUid = "40000000-0000-4000-8000-000000000002";
  const requestId = "40000000-0000-4000-8000-000000000003";
  await call(state, "/internal/friend/request", { id: requestId, requesterUid: peerUid, recipientUid: ownerUid, expiresAt: Date.now() + 60000 });
  const blocked = await call(state, "/internal/friend/block", { uid: ownerUid, blockedUid: peerUid, blocked: true });
  assert.equal(blocked.cancelledRequests.length, 1);
  assert.equal(blocked.cancelledRequests[0].id, requestId);
  const retry = await call(state, "/internal/friend/request", {
    id: "40000000-0000-4000-8000-000000000004", requesterUid: peerUid, recipientUid: ownerUid, expiresAt: Date.now() + 60000,
  });
  assert.equal(retry.error, "friend_blocked");
});

test("a registered Dosend UID cannot change key or share its auth UID", async () => {
  const state = createState();
  const ownerUid = "50000000-0000-4000-8000-000000000001";
  const register = (uid, authUid, key, deviceId) => call(state, "/internal/device/register", {
    uid, authUid, publicKey: key, keyHash: key === "key-a" ? "a".repeat(64) : "b".repeat(64), certificateFingerprint: key === "key-a" ? "c".repeat(64) : "d".repeat(64), candidateDeviceId: deviceId,
  });
  assert.equal((await register(ownerUid, "auth-owner", "key-a", "ABCD1234")).ok, true);
  assert.equal((await register(ownerUid, "auth-other", "key-b", "EFGH5678")).error, "identity_conflict");
  assert.equal((await register("50000000-0000-4000-8000-000000000002", "auth-owner", "key-b", "EFGH5678")).error, "auth_identity_conflict");
});

test("same-key proof can recover a new anonymous auth account without changing public identity", async () => {
  const state = createState();
  const uid = "60000000-0000-4000-8000-000000000001";
  const initial = await call(state, "/internal/device/register", {
    uid, authUid: "auth-before", publicKey: "same-key", keyHash: "a".repeat(64),
    certificateFingerprint: "c".repeat(64), candidateDeviceId: "ABCD1234",
  });
  assert.equal(initial.ok, true);
  assert.equal((await call(state, "/internal/presence", {
    uid, authUid: "auth-before", sequence: 1, expiresAt: Date.now() + 30000,
    value: { deviceUid: uid, candidates: ["candidate:1 1 UDP 1 203.0.113.1 3000 typ srflx"] }, online: true,
  })).ok, true);
  const renewed = await call(state, "/internal/device/register", {
    uid, authUid: "auth-after", publicKey: "same-key", keyHash: "a".repeat(64),
    certificateFingerprint: "c".repeat(64), candidateDeviceId: "ABCD1234",
  });
  assert.equal(renewed.ok, true);
  assert.equal(renewed.registration.device_id, "ABCD1234");
  assert.equal(renewed.registration.auth_uid, "auth-after");
  assert.equal((await call(state, "/internal/presence", {
    uid, authUid: "auth-after", sequence: 1, expiresAt: Date.now() + 30000,
    value: { deviceUid: uid, candidates: ["candidate:1 1 UDP 1 203.0.113.1 3000 typ srflx"] }, online: true,
  })).ok, true);
});

test("only a sender can cancel an unaccepted transfer session and retries are idempotent", async () => {
  const state = createState();
  const id = "70000000-0000-4000-8000-000000000003";
  const senderUid = "70000000-0000-4000-8000-000000000001";
  const receiverUid = "70000000-0000-4000-8000-000000000002";
  const expiresAt = Date.now() + 90000;
  await call(state, "/internal/session/create", {
    id, senderUid, receiverUid, payload: { receiverEventId: "event-id" }, expiresAt,
  });
  await call(state, "/internal/session/activate", { id });

  assert.equal((await call(state, "/internal/session/cancel", { id, actorUid: receiverUid })).error, "not_sender");
  const cancelled = await call(state, "/internal/session/cancel", { id, actorUid: senderUid });
  assert.equal(cancelled.session.state, "cancelled");
  const retried = await call(state, "/internal/session/cancel", { id, actorUid: senderUid });
  assert.equal(retried.duplicate, true);
  assert.equal((await call(state, "/internal/session/transition", { id, actorUid: receiverUid, decision: "accept" })).error, "invalid_transition");
});

test("accepted transfer sessions remain accepted when candidates are recorded", async () => {
  const state = createState();
  const id = "80000000-0000-4000-8000-000000000003";
  const senderUid = "80000000-0000-4000-8000-000000000001";
  const receiverUid = "80000000-0000-4000-8000-000000000002";
  await call(state, "/internal/session/create", {
    id, senderUid, receiverUid, payload: {}, expiresAt: Date.now() + 90000,
  });
  await call(state, "/internal/session/activate", { id });
  assert.equal((await call(state, "/internal/session/transition", { id, actorUid: receiverUid, decision: "accept" })).session.state, "accepted");
  assert.equal((await call(state, "/internal/session/candidate", {
    id, actorUid: senderUid, candidateId: "srflx-1", candidate: "candidate:1 1 UDP 1 8.8.8.8 53318 typ srflx",
  })).ok, true);
  assert.equal((await call(state, "/internal/session/read", { id })).session.state, "accepted");
});

test("accepted transfer sessions get a bounded lifetime for long direct transfers", async () => {
  const originalNow = Date.now;
  const now = originalNow();
  Date.now = () => now;
  try {
    const state = createState();
    const id = "90000000-0000-4000-8000-000000000003";
    const senderUid = "90000000-0000-4000-8000-000000000001";
    const receiverUid = "90000000-0000-4000-8000-000000000002";
    await call(state, "/internal/session/create", {
      id, senderUid, receiverUid, payload: {}, expiresAt: now + 90000,
    });
    await call(state, "/internal/session/activate", { id });
    const accepted = await call(state, "/internal/session/transition", {
      id, actorUid: receiverUid, decision: "accept",
    });
    assert.equal(accepted.session.state, "accepted");
    assert.equal(accepted.session.expires_at, now + 24 * 60 * 60 * 1000);
    await state.alarm();
    assert.equal(state.ctx.storage.alarm, accepted.session.expires_at + 1000);
  } finally {
    Date.now = originalNow;
  }
});

test("ICE restart relays are participant-bound, bounded, and replay-safe", async () => {
  const state = createState();
  const id = "a0000000-0000-4000-8000-000000000003";
  const senderUid = "a0000000-0000-4000-8000-000000000001";
  const receiverUid = "a0000000-0000-4000-8000-000000000002";
  const restartId = "a0000000-0000-4000-8000-000000000004";
  const offerDigest = "a".repeat(64);
  const answerDigest = "b".repeat(64);
  await call(state, "/internal/session/create", {
    id, senderUid, receiverUid, payload: {}, expiresAt: Date.now() + 90000,
  });
  await call(state, "/internal/session/activate", { id });
  await call(state, "/internal/session/transition", { id, actorUid: receiverUid, decision: "accept" });

  const offer = await call(state, "/internal/session/ice-restart", {
    id, actorUid: senderUid, restartId, phase: "offer", descriptionDigest: offerDigest,
  });
  assert.equal(offer.ok, true);
  assert.ok(offer.expiresAt <= Date.now() + 90000);
  assert.equal(state.ctx.storage.alarm, offer.expiresAt + 1000);
  assert.equal((await call(state, "/internal/session/ice-restart", {
    id, actorUid: senderUid, restartId, phase: "offer", descriptionDigest: "c".repeat(64),
  })).error, "restart_replay");
  assert.equal((await call(state, "/internal/session/ice-restart", {
    id, actorUid: receiverUid, restartId, phase: "offer", descriptionDigest: offerDigest,
  })).error, "restart_replay");

  const answer = await call(state, "/internal/session/ice-restart", {
    id, actorUid: receiverUid, restartId, phase: "answer", descriptionDigest: answerDigest,
  });
  assert.equal(answer.ok, true);
  assert.equal((await call(state, "/internal/session/ice-restart", {
    id, actorUid: receiverUid, restartId, phase: "answer", descriptionDigest: answerDigest,
  })).duplicate, true);
  assert.equal((await call(state, "/internal/session/ice-restart", {
    id, actorUid: receiverUid, restartId, phase: "answer", descriptionDigest: "d".repeat(64),
  })).error, "restart_replay");
  assert.equal((await call(state, "/internal/session/ice-restart", {
    id, actorUid: senderUid, restartId, phase: "answer", descriptionDigest: answerDigest,
  })).error, "restart_replay");
});
