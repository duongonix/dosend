const MAX_PENDING_EVENTS = 64;

export function database(env) {
  if (!env.DB) throw new Error("database_not_configured");
  return env.DB;
}

export async function getDevice(env, uid) {
  const row = await database(env).prepare("SELECT * FROM devices WHERE uid = ?").bind(uid).first();
  return row ? device(row) : null;
}

export async function getDeviceById(env, deviceId) {
  const row = await database(env).prepare("SELECT * FROM devices WHERE device_id = ?").bind(deviceId).first();
  return row ? device(row) : null;
}

export async function claimDevice(env, record) {
  const now = Date.now();
  try {
    await database(env).prepare(
      "INSERT INTO devices(uid, public_key, key_hash, certificate_fingerprint, device_id, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
    ).bind(record.uid, record.publicKey, record.keyHash, record.fingerprint, record.deviceId, now, now).run();
    return { device: await getDevice(env, record.uid), created: true };
  } catch {
    const existing = await getDevice(env, record.uid);
    if (existing) {
      if (existing.publicKey !== record.publicKey || existing.keyHash !== record.keyHash
          || existing.fingerprint !== record.fingerprint) return { error: "identity_conflict" };
      await database(env).prepare("UPDATE devices SET updated_at = ? WHERE uid = ?").bind(now, record.uid).run();
      return { device: { ...existing, updatedAt: now }, created: false };
    }
    const collision = await database(env).prepare(
      "SELECT uid, device_id, key_hash, certificate_fingerprint FROM devices WHERE device_id = ? OR key_hash = ? OR certificate_fingerprint = ? LIMIT 1",
    ).bind(record.deviceId, record.keyHash, record.fingerprint).first();
    if (collision?.device_id === record.deviceId) return { error: "device_id_collision" };
    if (collision) return { error: "identity_conflict" };
    return { error: "registration_unavailable" };
  }
}

export async function saveDeviceName(env, uid, displayName) {
  await database(env).prepare("UPDATE devices SET display_name = ?, updated_at = ? WHERE uid = ?")
    .bind(displayName, Date.now(), uid).run();
}

export async function issueSession(env, uid, tokenHash, expiresAt) {
  const now = Date.now();
  const db = database(env);
  await db.prepare("DELETE FROM auth_sessions WHERE expires_at <= ? OR revoked_at IS NOT NULL").bind(now).run();
  await db.prepare("INSERT INTO auth_sessions(token_hash, device_uid, created_at, expires_at) VALUES (?, ?, ?, ?)")
    .bind(tokenHash, uid, now, expiresAt).run();
}

export async function validateSession(env, uid, tokenHash, now = Date.now()) {
  const row = await database(env).prepare(
    "SELECT expires_at FROM auth_sessions WHERE token_hash = ? AND device_uid = ? AND expires_at > ? AND revoked_at IS NULL",
  ).bind(tokenHash, uid, now).first();
  return row?.expires_at ?? null;
}

export async function revokeDeviceSessions(env, uid, now = Date.now()) {
  await database(env).prepare("UPDATE auth_sessions SET revoked_at = ? WHERE device_uid = ? AND revoked_at IS NULL")
    .bind(now, uid).run();
}

export async function findFriendRequest(env, id) {
  return database(env).prepare("SELECT * FROM friend_requests WHERE id = ?").bind(id).first();
}

export async function createFriendRequest(env, id, requesterUid, recipientUid, expiresAt) {
  const db = database(env);
  const [target, blocked, friendship, pending] = await Promise.all([
    getDevice(env, recipientUid),
    db.prepare("SELECT 1 AS yes FROM blocked_devices WHERE (owner_uid = ? AND blocked_uid = ?) OR (owner_uid = ? AND blocked_uid = ?) LIMIT 1")
      .bind(requesterUid, recipientUid, recipientUid, requesterUid).first(),
    db.prepare("SELECT COUNT(*) AS count FROM friendships WHERE (uid = ? AND friend_uid = ?) OR (uid = ? AND friend_uid = ?)")
      .bind(requesterUid, recipientUid, recipientUid, requesterUid).first(),
    db.prepare("SELECT * FROM friend_requests WHERE state = 'pending' AND expires_at > ? AND ((requester_uid = ? AND recipient_uid = ?) OR (requester_uid = ? AND recipient_uid = ?)) LIMIT 1")
      .bind(Date.now(), requesterUid, recipientUid, recipientUid, requesterUid).first(),
  ]);
  if (!target) return { error: "device_not_found" };
  if (blocked) return { error: "friend_blocked" };
  if (friendship?.count === 2) return { error: "already_friends" };
  if (pending) return { request: pending, duplicate: true };
  try {
    await db.prepare("INSERT INTO friend_requests(id, requester_uid, recipient_uid, state, created_at, expires_at) VALUES (?, ?, ?, 'pending', ?, ?)")
      .bind(id, requesterUid, recipientUid, Date.now(), expiresAt).run();
  } catch {
    const raced = await db.prepare("SELECT * FROM friend_requests WHERE state = 'pending' AND ((requester_uid = ? AND recipient_uid = ?) OR (requester_uid = ? AND recipient_uid = ?)) LIMIT 1")
      .bind(requesterUid, recipientUid, recipientUid, requesterUid).first();
    if (raced) return { request: raced, duplicate: true };
    return { error: "friend_request_unavailable" };
  }
  return { request: await findFriendRequest(env, id), duplicate: false };
}

export async function decideFriendRequest(env, id, actorUid, accepted) {
  const db = database(env);
  const current = await findFriendRequest(env, id);
  if (!current || current.expires_at <= Date.now()) return { error: "friend_request_expired" };
  if (current.recipient_uid !== actorUid) return { error: "not_friend_request_recipient" };
  const target = accepted ? "accepted" : "rejected";
  if (current.state === target) return { request: current, duplicate: true };
  if (current.state !== "pending") return { error: "friend_request_decided" };
  const statements = [db.prepare(
    "UPDATE friend_requests SET state = ? WHERE id = ? AND state = 'pending' AND expires_at > ?",
  ).bind(target, id, Date.now())];
  if (accepted) {
    const now = Date.now();
    statements.push(
      db.prepare("INSERT OR IGNORE INTO friendships(uid, friend_uid, created_at) SELECT requester_uid, recipient_uid, ? FROM friend_requests WHERE id = ? AND state = 'accepted'")
        .bind(now, id),
      db.prepare("INSERT OR IGNORE INTO friendships(uid, friend_uid, created_at) SELECT recipient_uid, requester_uid, ? FROM friend_requests WHERE id = ? AND state = 'accepted'")
        .bind(now, id),
    );
  }
  await db.batch(statements);
  const request = await findFriendRequest(env, id);
  if (request?.state !== target) return { error: "friend_request_decided" };
  return { request, duplicate: false };
}

export async function cancelFriendRequest(env, id, actorUid) {
  const db = database(env);
  const current = await findFriendRequest(env, id);
  if (!current || current.expires_at <= Date.now()) return { error: "friend_request_expired" };
  if (current.requester_uid !== actorUid) return { error: "not_friend_request_sender" };
  if (current.state === "cancelled") return { request: current, duplicate: true };
  if (current.state !== "pending") return { error: "friend_request_decided" };
  await db.prepare("UPDATE friend_requests SET state = 'cancelled' WHERE id = ? AND state = 'pending'").bind(id).run();
  return { request: await findFriendRequest(env, id), duplicate: false };
}

export async function removeFriend(env, uid, friendUid) {
  const db = database(env);
  await db.batch([
    db.prepare("DELETE FROM friendships WHERE uid = ? AND friend_uid = ?").bind(uid, friendUid),
    db.prepare("DELETE FROM friendships WHERE uid = ? AND friend_uid = ?").bind(friendUid, uid),
  ]);
}

export async function blockDevice(env, uid, blockedUid, blocked) {
  const db = database(env);
  const cancelled = blocked ? await db.prepare(
    "SELECT id, requester_uid, recipient_uid FROM friend_requests WHERE state = 'pending' AND ((requester_uid = ? AND recipient_uid = ?) OR (requester_uid = ? AND recipient_uid = ?))",
  ).bind(uid, blockedUid, blockedUid, uid).all() : { results: [] };
  const statements = blocked
    ? [
      db.prepare("INSERT OR IGNORE INTO blocked_devices(owner_uid, blocked_uid, created_at) VALUES (?, ?, ?)")
        .bind(uid, blockedUid, Date.now()),
      db.prepare("DELETE FROM friendships WHERE (uid = ? AND friend_uid = ?) OR (uid = ? AND friend_uid = ?)")
        .bind(uid, blockedUid, blockedUid, uid),
      db.prepare("UPDATE friend_requests SET state = 'cancelled' WHERE state = 'pending' AND ((requester_uid = ? AND recipient_uid = ?) OR (requester_uid = ? AND recipient_uid = ?))")
        .bind(uid, blockedUid, blockedUid, uid),
    ]
    : [db.prepare("DELETE FROM blocked_devices WHERE owner_uid = ? AND blocked_uid = ?").bind(uid, blockedUid)];
  await db.batch(statements);
  return cancelled.results ?? [];
}

export async function friendshipAllowed(env, uid, friendUid) {
  const result = await database(env).prepare(
    "SELECT COUNT(*) AS count FROM friendships WHERE (uid = ? AND friend_uid = ?) OR (uid = ? AND friend_uid = ?)",
  ).bind(uid, friendUid, friendUid, uid).first();
  const blocked = await database(env).prepare(
    "SELECT 1 AS yes FROM blocked_devices WHERE (owner_uid = ? AND blocked_uid = ?) OR (owner_uid = ? AND blocked_uid = ?) LIMIT 1",
  ).bind(uid, friendUid, friendUid, uid).first();
  return result?.count === 2 && !blocked;
}

export async function listFriends(env, uid) {
  const result = await database(env).prepare(
    "SELECT d.uid AS friend_uid, d.device_id, d.key_hash, d.certificate_fingerprint, d.display_name, f.created_at FROM friendships f JOIN devices d ON d.uid = f.friend_uid WHERE f.uid = ? ORDER BY f.created_at DESC LIMIT 100",
  ).bind(uid).all();
  return result.results ?? [];
}

export async function listFriendRequests(env, uid, direction) {
  const column = direction === "incoming" ? "r.requester_uid" : "r.recipient_uid";
  const result = await database(env).prepare(
    `SELECT r.*, d.device_id, d.display_name FROM friend_requests r JOIN devices d ON d.uid = ${column} WHERE r.${direction === "incoming" ? "recipient_uid" : "requester_uid"} = ? AND r.state = 'pending' AND r.expires_at > ? ORDER BY r.created_at DESC LIMIT 100`,
  ).bind(uid, Date.now()).all();
  return result.results ?? [];
}

export async function enqueueEvent(env, uid, event) {
  const db = database(env);
  const now = Date.now();
  await db.prepare("DELETE FROM durable_events WHERE receiver_uid = ? AND expires_at <= ?").bind(uid, now).run();
  const duplicate = await db.prepare("SELECT 1 AS yes FROM durable_events WHERE receiver_uid = ? AND event_id = ?")
    .bind(uid, event.eventId).first();
  if (duplicate) return { queued: true, duplicate: true };
  const count = await db.prepare(
    "SELECT COUNT(*) AS count FROM durable_events WHERE receiver_uid = ? AND delivered_at IS NULL",
  ).bind(uid).first();
  if ((count?.count ?? 0) >= MAX_PENDING_EVENTS) return { error: "receiver_inbox_full" };
  await db.prepare(
    "INSERT OR IGNORE INTO durable_events(receiver_uid, event_id, event_type, payload, created_at, expires_at) VALUES (?, ?, ?, ?, ?, ?)",
  ).bind(uid, event.eventId, event.type, JSON.stringify(event), now, event.expiresAt).run();
  return { queued: true };
}

export async function pendingEvents(env, uid) {
  const result = await database(env).prepare(
    "SELECT event_id, event_type, payload, created_at, expires_at FROM durable_events WHERE receiver_uid = ? AND delivered_at IS NULL AND expires_at > ? ORDER BY created_at ASC LIMIT ?",
  ).bind(uid, Date.now(), MAX_PENDING_EVENTS).all();
  return result.results ?? [];
}

export async function acknowledgeEvent(env, uid, eventId) {
  await database(env).prepare(
    "UPDATE durable_events SET delivered_at = ? WHERE receiver_uid = ? AND event_id = ?",
  ).bind(Date.now(), uid, eventId).run();
}

export async function cleanupExpired(env) {
  const db = database(env);
  const now = Date.now();
  const results = await db.batch([
    db.prepare("DELETE FROM durable_events WHERE expires_at <= ? OR delivered_at <= ?")
      .bind(now, now - 7 * 86400000),
    db.prepare("DELETE FROM auth_sessions WHERE expires_at <= ? OR revoked_at <= ?")
      .bind(now, now - 7 * 86400000),
    db.prepare("DELETE FROM friend_requests WHERE expires_at <= ? OR (state != 'pending' AND created_at <= ?)")
      .bind(now - 30 * 86400000, now - 90 * 86400000),
  ]);
  return results.reduce((sum, result) => sum + (result.meta?.changes ?? 0), 0);
}

function device(row) {
  return {
    uid: row.uid,
    publicKey: row.public_key,
    keyHash: row.key_hash,
    fingerprint: row.certificate_fingerprint,
    deviceId: row.device_id,
    displayName: row.display_name ?? null,
    createdAt: row.created_at,
    updatedAt: row.updated_at,
  };
}
