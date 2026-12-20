const MAX_ACCEPTED_SESSION_MS = 24 * 60 * 60 * 1000;

export class SignalingState {
  constructor(ctx, env) {
    this.ctx = ctx;
    this.env = env;
    this.sql = ctx.storage.sql;
    this.ready = ctx.blockConcurrencyWhile(async () => {
      this.sql.exec("CREATE TABLE IF NOT EXISTS challenges (uid TEXT PRIMARY KEY, auth_uid TEXT NOT NULL, public_key TEXT NOT NULL, key_hash TEXT NOT NULL, nonce TEXT NOT NULL, expires_at INTEGER NOT NULL, mode TEXT NOT NULL, certificate_fingerprint TEXT NOT NULL DEFAULT '', preferred_device_id TEXT)");
      this.sql.exec("CREATE TABLE IF NOT EXISTS registrations (uid TEXT PRIMARY KEY, auth_uid TEXT NOT NULL, public_key TEXT NOT NULL, key_hash TEXT NOT NULL, created_at INTEGER NOT NULL)");
      this.sql.exec("CREATE TABLE IF NOT EXISTS auth_bindings (auth_uid TEXT PRIMARY KEY, uid TEXT NOT NULL)");
      this.sql.exec("CREATE TABLE IF NOT EXISTS replay (nonce TEXT PRIMARY KEY, expires_at INTEGER NOT NULL)");
      this.sql.exec("CREATE TABLE IF NOT EXISTS inbox_tickets (ticket_hash TEXT PRIMARY KEY, uid TEXT NOT NULL, expires_at INTEGER NOT NULL, session_expires_at INTEGER NOT NULL)");
      this.sql.exec("CREATE TABLE IF NOT EXISTS counters (name TEXT PRIMARY KEY, window_at INTEGER NOT NULL, count INTEGER NOT NULL)");
      this.sql.exec("CREATE TABLE IF NOT EXISTS sessions (id TEXT PRIMARY KEY, sender_uid TEXT NOT NULL, receiver_uid TEXT NOT NULL, state TEXT NOT NULL, expires_at INTEGER NOT NULL, payload TEXT NOT NULL, created_at INTEGER NOT NULL)");
      this.sql.exec("CREATE TABLE IF NOT EXISTS candidates (session_id TEXT NOT NULL, device_uid TEXT NOT NULL, candidate_id TEXT NOT NULL, value TEXT NOT NULL, PRIMARY KEY(session_id, device_uid, candidate_id))");
      this.sql.exec("CREATE TABLE IF NOT EXISTS ice_restarts (session_id TEXT NOT NULL, restart_id TEXT NOT NULL, initiator_uid TEXT NOT NULL, state TEXT NOT NULL, expires_at INTEGER NOT NULL, created_at INTEGER NOT NULL, offer_digest TEXT NOT NULL DEFAULT '', answer_digest TEXT NOT NULL DEFAULT '', PRIMARY KEY(session_id, restart_id))");
      try { this.sql.exec("ALTER TABLE ice_restarts ADD COLUMN offer_digest TEXT NOT NULL DEFAULT ''"); } catch {}
      try { this.sql.exec("ALTER TABLE ice_restarts ADD COLUMN answer_digest TEXT NOT NULL DEFAULT ''"); } catch {}
      this.sql.exec("CREATE TABLE IF NOT EXISTS presence (uid TEXT PRIMARY KEY, auth_uid TEXT NOT NULL, sequence INTEGER NOT NULL, expires_at INTEGER NOT NULL, value TEXT NOT NULL)");
      this.sql.exec("CREATE TABLE IF NOT EXISTS flags (name TEXT PRIMARY KEY, value TEXT NOT NULL)");
      this.sql.exec("CREATE TABLE IF NOT EXISTS registered_devices (uid TEXT PRIMARY KEY, auth_uid TEXT NOT NULL UNIQUE, public_key TEXT NOT NULL, key_hash TEXT NOT NULL, certificate_fingerprint TEXT NOT NULL DEFAULT '', device_id TEXT NOT NULL UNIQUE, created_at INTEGER NOT NULL)");
      try { this.sql.exec("ALTER TABLE challenges ADD COLUMN certificate_fingerprint TEXT NOT NULL DEFAULT ''"); } catch {}
      try { this.sql.exec("ALTER TABLE challenges ADD COLUMN preferred_device_id TEXT"); } catch {}
      try { this.sql.exec("ALTER TABLE registered_devices ADD COLUMN certificate_fingerprint TEXT NOT NULL DEFAULT ''"); } catch {}
      this.sql.exec("CREATE TABLE IF NOT EXISTS friend_requests (id TEXT PRIMARY KEY, requester_uid TEXT NOT NULL, recipient_uid TEXT NOT NULL, state TEXT NOT NULL, expires_at INTEGER NOT NULL, created_at INTEGER NOT NULL)");
      this.sql.exec("CREATE TABLE IF NOT EXISTS friendships (uid TEXT NOT NULL, friend_uid TEXT NOT NULL, created_at INTEGER NOT NULL, PRIMARY KEY(uid, friend_uid))");
      this.sql.exec("CREATE TABLE IF NOT EXISTS blocked_devices (owner_uid TEXT NOT NULL, blocked_uid TEXT NOT NULL, created_at INTEGER NOT NULL, PRIMARY KEY(owner_uid, blocked_uid))");
      this.sql.exec("CREATE TABLE IF NOT EXISTS inbox_events (event_id TEXT PRIMARY KEY, event_type TEXT NOT NULL, expires_at INTEGER NOT NULL, payload TEXT NOT NULL, created_at INTEGER NOT NULL)");
    });
  }

  async fetch(request) {
    await this.ready;
    if (new URL(request.url).pathname === "/internal/websocket") return this.openWebSocket(request);
    let body = {};
    try { body = await request.json(); } catch { return reply({ error: "invalid_json" }, 400); }
    const path = new URL(request.url).pathname;
    try {
      if (path === "/internal/rate") return this.rate(body);
      if (path === "/internal/challenge") return this.challenge(body);
      if (path === "/internal/consume-challenge") return this.consumeChallenge(body);
      if (path === "/internal/replay") return this.consumeNonce(body);
      if (path === "/internal/inbox/ticket/issue") return this.issueInboxTicket(body);
      if (path === "/internal/inbox/ticket/consume") return this.consumeInboxTicket(body);
      if (path === "/internal/device/register") return this.registerDevice(body);
      if (path === "/internal/device-id/lookup") return this.lookupDeviceId(body);
      if (path === "/internal/friend/request") return this.createFriendRequest(body);
      if (path === "/internal/friend/decision") return this.decideFriendRequest(body);
      if (path === "/internal/friend/cancel") return this.cancelFriendRequest(body);
      if (path === "/internal/friend/remove") return this.removeFriend(body);
      if (path === "/internal/friend/block") return this.blockDevice(body);
      if (path === "/internal/friend/list") return this.listFriends(body);
      if (path === "/internal/friend/requests") return this.listFriendRequests(body);
      if (path === "/internal/friend/allowed") return this.isFriend(body);
      if (path === "/internal/presence") return this.updatePresence(body);
      if (path === "/internal/presence/read") return this.readPresence(body);
      if (path === "/internal/event/enqueue") return this.enqueueEvent(body);
      if (path === "/internal/event/ack") return this.acknowledgeEvent(body);
      if (path === "/internal/sockets/close") return this.closeSockets(body);
      if (path === "/internal/session/create") return this.createSession(body);
      if (path === "/internal/session/activate") return this.activateSession(body);
      if (path === "/internal/session/transition") return this.transitionSession(body);
      if (path === "/internal/session/cancel") return this.cancelSession(body);
      if (path === "/internal/session/candidate") return this.addCandidate(body);
      if (path === "/internal/session/ice-restart") return this.iceRestart(body);
      if (path === "/internal/session/read") return this.readSession(body);
      return reply({ error: "not_found" }, 404);
    } catch {
      return reply({ error: "state_unavailable" }, 503);
    }
  }

  async alarm() {
    await this.ready;
    const now = Date.now();
    const counterCutoff = now - 60 * 60 * 1000;
    this.sql.exec("DELETE FROM candidates WHERE session_id IN (SELECT id FROM sessions WHERE expires_at <= ?)", now);
    this.sql.exec("DELETE FROM ice_restarts WHERE expires_at <= ?", now);
    this.sql.exec("DELETE FROM inbox_events WHERE expires_at <= ?", now);
    this.sql.exec("DELETE FROM sessions WHERE expires_at <= ?", now);
    this.sql.exec("DELETE FROM replay WHERE expires_at <= ?", now);
    this.sql.exec("DELETE FROM inbox_tickets WHERE expires_at <= ? OR session_expires_at <= ?", now, now);
    this.sql.exec("DELETE FROM challenges WHERE expires_at <= ?", now);
    this.sql.exec("DELETE FROM friend_requests WHERE expires_at <= ? OR (state != 'pending' AND created_at <= ?)", now, now - 30 * 86400000);
    this.sql.exec("DELETE FROM counters WHERE window_at <= ?", counterCutoff);
    const next = this.sql.exec(`SELECT MIN(expiry_at) AS expiry_at FROM (
      SELECT MIN(expires_at) AS expiry_at FROM sessions
      UNION ALL SELECT MIN(expires_at) FROM challenges
      UNION ALL SELECT MIN(expires_at) FROM replay
      UNION ALL SELECT MIN(CASE WHEN state = 'pending' THEN expires_at ELSE created_at + 2592000000 END) FROM friend_requests
      UNION ALL SELECT MIN(window_at + 3600000) FROM counters
    )`).toArray()[0]?.expiry_at;
    const sockets = this.ctx.getWebSockets?.() ?? [];
    for (const socket of sockets) {
      const expiresAt = socket.deserializeAttachment()?.expiresAt;
      if (Number.isSafeInteger(expiresAt) && expiresAt <= now) socket.close(4001, "session expired");
    }
    const socketExpiry = sockets.map((socket) => socket.deserializeAttachment()?.expiresAt)
      .filter((expiresAt) => Number.isSafeInteger(expiresAt) && expiresAt > now);
    const nextExpiry = Math.min(Number.isSafeInteger(next) ? next : Number.MAX_SAFE_INTEGER,
      ...socketExpiry, Number.MAX_SAFE_INTEGER);
    if (Number.isSafeInteger(nextExpiry) && nextExpiry !== Number.MAX_SAFE_INTEGER) {
      await this.ctx.storage.setAlarm(Math.max(now + 1000, nextExpiry + 1000));
    }
  }

  async openWebSocket(request) {
    const url = new URL(request.url);
    const uid = url.searchParams.get("uid");
    const expiresAt = Number(url.searchParams.get("expiresAt"));
    if (request.headers.get("upgrade")?.toLowerCase() !== "websocket"
        || !validUuid(uid) || !Number.isSafeInteger(expiresAt) || expiresAt <= Date.now()) {
      return reply({ error: "invalid_websocket" }, 400);
    }
    const sockets = this.ctx.getWebSockets();
    if (sockets.length >= 4) return reply({ error: "connection_limit" }, 429);
    const pair = new WebSocketPair();
    const [client, server] = Object.values(pair);
    this.ctx.acceptWebSocket(server);
    server.serializeAttachment({ uid, expiresAt });
    server.send(JSON.stringify({ version: 1, type: "connection.ready" }));
    const events = this.sql.exec(
      "SELECT payload FROM inbox_events WHERE expires_at > ? ORDER BY created_at ASC LIMIT 64", Date.now(),
    ).toArray();
    for (const event of events) server.send(event.payload);
    await this.scheduleCleanup(expiresAt + 1000);
    return new Response(null, { status: 101, webSocket: client });
  }

  webSocketMessage(socket, message) {
    if (typeof message !== "string" || message.length > 4096) {
      socket.close(1009, "message too large");
      return;
    }
    let value;
    try { value = JSON.parse(message); } catch { socket.close(1007, "invalid message"); return; }
    if (value?.version === 1 && value.type === "heartbeat") {
      socket.send(JSON.stringify({ version: 1, type: "heartbeat", receivedAt: Date.now() }));
      return;
    }
    socket.close(1008, "unsupported message");
  }

  webSocketClose() {}

  webSocketError(socket) {
    try { socket.close(1011, "connection error"); } catch {}
  }

  enqueueEvent({ event }) {
    if (!event || !validUuid(event.eventId) || !validText(event.type, 64)
        || !Number.isSafeInteger(event.expiresAt) || event.expiresAt <= Date.now()
        || event.expiresAt > Date.now() + 7 * 86400000) return reply({ error: "invalid_event" }, 400);
    const payload = JSON.stringify({ version: 1, type: "event", payload: event });
    if (payload.length > 16384) return reply({ error: "event_too_large" }, 413);
    this.sql.exec("DELETE FROM inbox_events WHERE expires_at <= ?", Date.now());
    const existing = this.sql.exec("SELECT event_id FROM inbox_events WHERE event_id = ?", event.eventId).toArray()[0];
    if (existing) return reply({ queued: true, duplicate: true });
    const count = this.sql.exec("SELECT COUNT(*) AS count FROM inbox_events").toArray()[0]?.count ?? 0;
    if (count >= 64) return reply({ error: "receiver_inbox_full" }, 429);
    this.sql.exec("INSERT INTO inbox_events(event_id, event_type, expires_at, payload, created_at) VALUES (?, ?, ?, ?, ?)",
      event.eventId, event.type, event.expiresAt, payload, Date.now());
    for (const socket of this.ctx.getWebSockets()) {
      const attachment = socket.deserializeAttachment();
      if (attachment?.expiresAt > Date.now()) socket.send(payload);
    }
    return reply({ queued: true });
  }

  acknowledgeEvent({ eventId }) {
    if (!validUuid(eventId)) return reply({ error: "invalid_event" }, 400);
    this.sql.exec("DELETE FROM inbox_events WHERE event_id = ?", eventId);
    return reply({ acknowledged: true });
  }

  closeSockets({ code }) {
    const closeCode = Number.isInteger(code) && code >= 1000 && code <= 4999 ? code : 4001;
    for (const socket of this.ctx.getWebSockets()) socket.close(closeCode, "session renewed");
    return reply({ closed: true });
  }

  readPresence({ uid }) {
    if (!validUuid(uid)) return reply({ error: "invalid_device" }, 400);
    const row = this.sql.exec("SELECT value, expires_at FROM presence WHERE uid = ?", uid).toArray()[0];
    if (!row || row.expires_at <= Date.now()) {
      if (row) this.sql.exec("DELETE FROM presence WHERE uid = ?", uid);
      return reply({ presence: null });
    }
    return reply({ presence: JSON.parse(row.value) });
  }

  async rate({ key, limit, windowMs }) {
    if (typeof key !== "string" || key.length > 160 || !Number.isInteger(limit) || limit < 1 || limit > 200
        || !Number.isInteger(windowMs) || windowMs < 1000 || windowMs > 3600000) return reply({ error: "invalid_rate_limit" }, 400);
    const now = Date.now();
    this.sql.exec("DELETE FROM counters WHERE window_at <= ?", now - Math.max(windowMs, 3600000));
    await this.scheduleCleanup(now + 60 * 60 * 1000);
    const row = this.sql.exec("SELECT window_at, count FROM counters WHERE name = ?", key).toArray()[0];
    if (!row || now - row.window_at >= windowMs) {
      this.sql.exec("INSERT OR REPLACE INTO counters(name, window_at, count) VALUES (?, ?, 1)", key, now);
      return reply({ allowed: true });
    }
    if (row.count >= limit) return reply({ allowed: false }, 429);
    this.sql.exec("UPDATE counters SET count = count + 1 WHERE name = ?", key);
    return reply({ allowed: true });
  }

  async challenge({ uid, authUid, publicKey, keyHash, certificateFingerprint, preferredDeviceId, nonce, expiresAt, mode }) {
    if (!validText(uid, 64) || !validText(authUid, 128) || !validText(publicKey, 512)
        || !/^[0-9a-f]{64}$/u.test(keyHash ?? "") || !/^[0-9a-f]{64}$/u.test(certificateFingerprint ?? "")
        || !validText(nonce, 128) || !Number.isInteger(expiresAt)) return reply({ error: "invalid_challenge" }, 400);
    if (expiresAt <= Date.now() || expiresAt > Date.now() + 90000) return reply({ error: "challenge_expired" }, 400);
    if (!['claim', 'restore'].includes(mode)) return reply({ error: "invalid_challenge" }, 400);
    if (preferredDeviceId !== null && preferredDeviceId !== undefined && !/^[0-9A-HJKMNP-TV-Z]{8}$/u.test(preferredDeviceId)) return reply({ error: "invalid_device_id" }, 400);
    this.sql.exec("INSERT OR REPLACE INTO challenges(uid, auth_uid, public_key, key_hash, nonce, expires_at, mode, certificate_fingerprint, preferred_device_id) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
      uid, authUid, publicKey, keyHash, nonce, expiresAt, mode, certificateFingerprint, preferredDeviceId ?? null);
    await this.scheduleCleanup(expiresAt + 1000);
    return reply({ ok: true });
  }

  consumeChallenge({ uid, authUid }) {
    const row = this.sql.exec("SELECT * FROM challenges WHERE uid = ?", uid).toArray()[0];
    this.sql.exec("DELETE FROM challenges WHERE uid = ?", uid);
    if (!row || row.auth_uid !== authUid || row.expires_at <= Date.now()) return reply({ error: "challenge_expired" }, 410);
    return reply({ challenge: row });
  }

  async consumeNonce({ nonce, expiresAt }) {
    if (!validText(nonce, 128) || !Number.isInteger(expiresAt) || expiresAt <= Date.now() || expiresAt > Date.now() + 3600000) return reply({ error: "invalid_nonce" }, 400);
    this.sql.exec("DELETE FROM replay WHERE expires_at <= ?", Date.now());
    try { this.sql.exec("INSERT INTO replay(nonce, expires_at) VALUES (?, ?)", nonce, expiresAt); }
    catch { return reply({ error: "replay_detected" }, 409); }
    await this.scheduleCleanup(expiresAt + 1000);
    return reply({ ok: true });
  }

  async issueInboxTicket({ uid, ticketHash, expiresAt, sessionExpiresAt }) {
    const now = Date.now();
    if (!validUuid(uid) || !/^[0-9a-f]{64}$/u.test(ticketHash ?? "")
        || !Number.isSafeInteger(expiresAt) || expiresAt <= now || expiresAt > now + 30000
        || !Number.isSafeInteger(sessionExpiresAt) || sessionExpiresAt < expiresAt) return reply({ error: "invalid_ticket" }, 400);
    this.sql.exec("DELETE FROM inbox_tickets WHERE expires_at <= ? OR session_expires_at <= ?", now, now);
    this.sql.exec("INSERT INTO inbox_tickets(ticket_hash, uid, expires_at, session_expires_at) VALUES (?, ?, ?, ?)",
      ticketHash, uid, expiresAt, sessionExpiresAt);
    await this.scheduleCleanup(expiresAt + 1000);
    return reply({ ok: true });
  }

  consumeInboxTicket({ ticketHash }) {
    if (!/^[0-9a-f]{64}$/u.test(ticketHash ?? "")) return reply({ error: "invalid_ticket" }, 400);
    const entry = this.sql.exec("SELECT uid, expires_at, session_expires_at FROM inbox_tickets WHERE ticket_hash = ?", ticketHash).toArray()[0];
    this.sql.exec("DELETE FROM inbox_tickets WHERE ticket_hash = ?", ticketHash);
    if (!entry || entry.expires_at <= Date.now() || entry.session_expires_at <= Date.now()) return reply({ error: "invalid_ticket" }, 410);
    return reply({ ok: true, uid: entry.uid, expiresAt: entry.expires_at, sessionExpiresAt: entry.session_expires_at });
  }

  async scheduleCleanup(at) {
    const current = await this.ctx.storage.getAlarm();
    if (current === null || at < current) await this.ctx.storage.setAlarm(at);
  }

  registerDevice({ uid, authUid, publicKey, keyHash, certificateFingerprint, candidateDeviceId }) {
    if (!validUuid(uid) || !validText(authUid, 128) || !validText(publicKey, 256)
        || !/^[0-9a-f]{64}$/u.test(keyHash ?? "") || !/^[0-9a-f]{64}$/u.test(certificateFingerprint ?? "")
        || !/^[0-9A-HJKMNP-TV-Z]{8}$/u.test(candidateDeviceId ?? "")) {
      return reply({ error: "invalid_registration" }, 400);
    }
    const existing = this.sql.exec("SELECT * FROM registered_devices WHERE uid = ?", uid).toArray()[0];
    const authOwner = this.sql.exec("SELECT uid FROM registered_devices WHERE auth_uid = ?", authUid).toArray()[0];
    if (authOwner && authOwner.uid !== uid) return reply({ error: "auth_identity_conflict" }, 409);
    if (existing) {
      if (existing.public_key !== publicKey || existing.key_hash !== keyHash
          || (existing.certificate_fingerprint && existing.certificate_fingerprint !== certificateFingerprint)) return reply({ error: "identity_conflict" }, 409);
      if (existing.auth_uid !== authUid) {
        this.sql.exec("UPDATE registered_devices SET auth_uid = ?, certificate_fingerprint = ? WHERE uid = ?", authUid, certificateFingerprint, uid);
        this.sql.exec("DELETE FROM presence WHERE uid = ?", uid);
      } else if (!existing.certificate_fingerprint) {
        this.sql.exec("UPDATE registered_devices SET certificate_fingerprint = ? WHERE uid = ?", certificateFingerprint, uid);
      }
      const registration = { ...existing, auth_uid: authUid, certificate_fingerprint: certificateFingerprint };
      return reply({ registration, created: false });
    }
    const idOwner = this.sql.exec("SELECT uid FROM registered_devices WHERE device_id = ?", candidateDeviceId).toArray()[0];
    if (idOwner) return reply({ error: "device_id_collision" }, 409);
    const createdAt = Date.now();
    try {
      this.sql.exec("INSERT INTO registered_devices(uid, auth_uid, public_key, key_hash, certificate_fingerprint, device_id, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
        uid, authUid, publicKey, keyHash, certificateFingerprint, candidateDeviceId, createdAt);
    } catch {
      return reply({ error: "registry_unavailable" }, 503);
    }
    return reply({ registration: { uid, auth_uid: authUid, public_key: publicKey, key_hash: keyHash, certificate_fingerprint: certificateFingerprint, device_id: candidateDeviceId, created_at: createdAt }, created: true });
  }

  lookupDeviceId({ deviceId }) {
    if (!/^[0-9A-HJKMNP-TV-Z]{8}$/u.test(deviceId ?? "")) return reply({ error: "invalid_device_id" }, 400);
    const row = this.sql.exec("SELECT uid FROM registered_devices WHERE device_id = ?", deviceId).toArray()[0];
    return reply({ uid: row?.uid ?? null });
  }

  async createFriendRequest({ id, requesterUid, recipientUid, expiresAt }) {
    if (!validUuid(id) || !validUuid(requesterUid) || !validUuid(recipientUid) || requesterUid === recipientUid
        || !Number.isSafeInteger(expiresAt) || expiresAt <= Date.now() || expiresAt > Date.now() + 7 * 86400000) return reply({ error: "invalid_friend_request" }, 400);
    const blocked = this.sql.exec("SELECT owner_uid FROM blocked_devices WHERE (owner_uid = ? AND blocked_uid = ?) OR (owner_uid = ? AND blocked_uid = ?)", requesterUid, recipientUid, recipientUid, requesterUid).toArray()[0];
    if (blocked) return reply({ error: "friend_blocked" }, 403);
    if (this.sql.exec("SELECT uid FROM friendships WHERE uid = ? AND friend_uid = ?", requesterUid, recipientUid).toArray()[0]) return reply({ error: "already_friends" }, 409);
    const pending = this.sql.exec("SELECT * FROM friend_requests WHERE state = 'pending' AND expires_at > ? AND ((requester_uid = ? AND recipient_uid = ?) OR (requester_uid = ? AND recipient_uid = ?))", Date.now(), requesterUid, recipientUid, recipientUid, requesterUid).toArray()[0];
    if (pending) return reply({ request: pending, duplicate: true });
    const createdAt = Date.now();
    this.sql.exec("INSERT INTO friend_requests(id, requester_uid, recipient_uid, state, expires_at, created_at) VALUES (?, ?, ?, 'pending', ?, ?)", id, requesterUid, recipientUid, expiresAt, createdAt);
    await this.scheduleCleanup(expiresAt + 30000);
    return reply({ request: { id, requester_uid: requesterUid, recipient_uid: recipientUid, state: "pending", expires_at: expiresAt, created_at: createdAt }, duplicate: false });
  }

  decideFriendRequest({ id, actorUid, accepted }) {
    const request = this.sql.exec("SELECT * FROM friend_requests WHERE id = ?", id).toArray()[0];
    if (!request || request.expires_at <= Date.now()) return reply({ error: "friend_request_expired" }, 410);
    if (request.recipient_uid !== actorUid) return reply({ error: "not_friend_request_recipient" }, 403);
    const state = accepted === true ? "accepted" : accepted === false ? "rejected" : null;
    if (!state) return reply({ error: "invalid_friend_decision" }, 400);
    if (request.state === state) return reply({ request, accepted: state === "accepted", duplicate: true });
    if (request.state !== "pending") return reply({ error: "friend_request_decided" }, 409);
    if (state === "accepted") {
      const now = Date.now();
      this.sql.exec("INSERT OR IGNORE INTO friendships(uid, friend_uid, created_at) SELECT ?, ?, ? UNION ALL SELECT ?, ?, ?",
        request.requester_uid, request.recipient_uid, now, request.recipient_uid, request.requester_uid, now);
    }
    this.sql.exec("UPDATE friend_requests SET state = ? WHERE id = ? AND state = 'pending'", state, id);
    return reply({ request: { ...request, state }, accepted: state === "accepted" });
  }

  cancelFriendRequest({ id, actorUid }) {
    const request = this.sql.exec("SELECT * FROM friend_requests WHERE id = ?", id).toArray()[0];
    if (!request || request.expires_at <= Date.now()) return reply({ error: "friend_request_expired" }, 410);
    if (request.requester_uid !== actorUid) return reply({ error: "not_friend_request_sender" }, 403);
    if (request.state === "cancelled") return reply({ request, duplicate: true });
    if (request.state !== "pending") return reply({ error: "friend_request_decided" }, 409);
    this.sql.exec("UPDATE friend_requests SET state = 'cancelled' WHERE id = ? AND state = 'pending'", id);
    return reply({ request: { ...request, state: "cancelled" } });
  }

  removeFriend({ uid, friendUid }) {
    if (!validUuid(uid) || !validUuid(friendUid) || uid === friendUid) return reply({ error: "invalid_friend" }, 400);
    this.sql.exec("DELETE FROM friendships WHERE (uid = ? AND friend_uid = ?) OR (uid = ? AND friend_uid = ?)", uid, friendUid, friendUid, uid);
    return reply({ removed: true });
  }

  blockDevice({ uid, blockedUid, blocked }) {
    if (!validUuid(uid) || !validUuid(blockedUid) || uid === blockedUid || typeof blocked !== "boolean") return reply({ error: "invalid_block" }, 400);
    const cancelledRequests = blocked
      ? this.sql.exec("SELECT * FROM friend_requests WHERE state = 'pending' AND ((requester_uid = ? AND recipient_uid = ?) OR (requester_uid = ? AND recipient_uid = ?))", uid, blockedUid, blockedUid, uid).toArray()
      : [];
    if (blocked) {
      this.sql.exec("INSERT OR IGNORE INTO blocked_devices(owner_uid, blocked_uid, created_at) VALUES (?, ?, ?)", uid, blockedUid, Date.now());
      this.removeFriend({ uid, friendUid: blockedUid });
      this.sql.exec("UPDATE friend_requests SET state = 'cancelled' WHERE state = 'pending' AND ((requester_uid = ? AND recipient_uid = ?) OR (requester_uid = ? AND recipient_uid = ?))", uid, blockedUid, blockedUid, uid);
    } else this.sql.exec("DELETE FROM blocked_devices WHERE owner_uid = ? AND blocked_uid = ?", uid, blockedUid);
    return reply({ blocked, cancelledRequests });
  }

  listFriends({ uid }) {
    if (!validUuid(uid)) return reply({ error: "invalid_device" }, 400);
    const friends = this.sql.exec("SELECT friend_uid, created_at FROM friendships WHERE uid = ? ORDER BY created_at DESC LIMIT 100", uid).toArray();
    return reply({ friends });
  }

  listFriendRequests({ uid, direction }) {
    if (!validUuid(uid) || !["incoming", "outgoing"].includes(direction)) return reply({ error: "invalid_friend_request" }, 400);
    const field = direction === "incoming" ? "recipient_uid" : "requester_uid";
    const requests = this.sql.exec(`SELECT * FROM friend_requests WHERE ${field} = ? AND state = 'pending' AND expires_at > ? ORDER BY created_at DESC LIMIT 100`, uid, Date.now()).toArray();
    return reply({ requests });
  }

  isFriend({ uid, friendUid }) {
    if (!validUuid(uid) || !validUuid(friendUid)) return reply({ error: "invalid_device" }, 400);
    const friends = this.sql.exec("SELECT COUNT(*) AS count FROM friendships WHERE (uid = ? AND friend_uid = ?) OR (uid = ? AND friend_uid = ?)", uid, friendUid, friendUid, uid).toArray()[0];
    const blocked = this.sql.exec("SELECT 1 AS yes FROM blocked_devices WHERE (owner_uid = ? AND blocked_uid = ?) OR (owner_uid = ? AND blocked_uid = ?)", uid, friendUid, friendUid, uid).toArray()[0];
    return reply({ allowed: friends?.count === 2 && !blocked });
  }

  updatePresence({ uid, authUid, sequence, expiresAt, value, online }) {
    if (!validText(uid, 64) || !validText(authUid, 128) || !Number.isSafeInteger(sequence)
        || !Number.isInteger(expiresAt) || expiresAt > Date.now() + 90000) return reply({ error: "invalid_presence" }, 400);
    let previous = this.sql.exec("SELECT * FROM presence WHERE uid = ?", uid).toArray()[0];
    if (online && previous?.auth_uid !== authUid && authUid === uid) {
      this.sql.exec("DELETE FROM presence WHERE uid = ?", uid);
      previous = null;
    }
    if (!online) {
      if (previous?.auth_uid === authUid && sequence > previous.sequence) this.sql.exec("DELETE FROM presence WHERE uid = ?", uid);
      return reply({ ok: true });
    }
    if (previous && previous.auth_uid !== authUid && previous.expires_at > Date.now()) return reply({ error: "stale_presence" }, 409);
    if (previous && sequence < previous.sequence) return reply({ error: "stale_presence" }, 409);
    if (previous && sequence === previous.sequence) return reply({ ok: true, duplicate: true });
    this.sql.exec("INSERT OR REPLACE INTO presence(uid, auth_uid, sequence, expires_at, value) VALUES (?, ?, ?, ?, ?)", uid, authUid, sequence, expiresAt, JSON.stringify(value));
    return reply({ ok: true });
  }

  async createSession({ id, senderUid, receiverUid, payload, expiresAt }) {
    if (!validText(id, 64) || !validText(senderUid, 64) || !validText(receiverUid, 64)
        || !Number.isInteger(expiresAt) || expiresAt <= Date.now() || expiresAt > Date.now() + 180000) return reply({ error: "invalid_session" }, 400);
    const existing = this.sql.exec("SELECT * FROM sessions WHERE id = ?", id).toArray()[0];
    if (existing) {
      if (existing.sender_uid !== senderUid || existing.receiver_uid !== receiverUid) return reply({ error: "session_conflict" }, 409);
      return reply({ session: existing, created: false });
    }
    this.sql.exec("INSERT INTO sessions(id, sender_uid, receiver_uid, state, expires_at, payload, created_at) VALUES (?, ?, ?, 'creating', ?, ?, ?)",
      id, senderUid, receiverUid, expiresAt, JSON.stringify(payload), Date.now());
    await this.scheduleCleanup(expiresAt + 30000);
    return reply({ created: true });
  }

  activateSession({ id }) {
    const row = this.sql.exec("SELECT * FROM sessions WHERE id = ?", id).toArray()[0];
    if (!row || row.expires_at <= Date.now() || !["creating", "requested"].includes(row.state)) return reply({ error: "session_expired" }, 410);
    this.sql.exec("UPDATE sessions SET state = 'requested' WHERE id = ?", id);
    return reply({ session: { ...row, state: "requested" } });
  }

  async transitionSession({ id, actorUid, decision }) {
    const row = this.sql.exec("SELECT * FROM sessions WHERE id = ?", id).toArray()[0];
    if (!row || row.expires_at <= Date.now()) return reply({ error: "session_expired" }, 410);
    if (actorUid !== row.receiver_uid) return reply({ error: "not_receiver" }, 403);
    const target = decision === "accept" ? "accepted" : decision === "reject" ? "rejected" : null;
    if (!target) return reply({ error: "invalid_decision" }, 400);
    if (row.state === target) return reply({ session: { ...row, state: row.state }, duplicate: true });
    if (!["requested", "connecting"].includes(row.state)) return reply({ error: "invalid_transition" }, 409);
    const expiresAt = target === "accepted"
      ? Math.min(row.created_at + MAX_ACCEPTED_SESSION_MS, Date.now() + MAX_ACCEPTED_SESSION_MS)
      : row.expires_at;
    this.sql.exec("UPDATE sessions SET state = ?, expires_at = ? WHERE id = ? AND state IN ('requested', 'connecting')", target, expiresAt, id);
    if (target === "accepted") await this.scheduleCleanup(expiresAt + 1000);
    return reply({ session: { ...row, state: target, expires_at: expiresAt }, duplicate: false });
  }

  cancelSession({ id, actorUid }) {
    const row = this.sql.exec("SELECT * FROM sessions WHERE id = ?", id).toArray()[0];
    if (!row || row.expires_at <= Date.now()) return reply({ error: "session_expired" }, 410);
    if (actorUid !== row.sender_uid) return reply({ error: "not_sender" }, 403);
    if (row.state === "cancelled") return reply({ session: row, duplicate: true });
    if (!["requested", "connecting"].includes(row.state)) return reply({ error: "invalid_transition" }, 409);
    this.sql.exec("UPDATE sessions SET state = 'cancelled' WHERE id = ? AND state IN ('requested', 'connecting')", id);
    return reply({ session: { ...row, state: "cancelled" }, duplicate: false });
  }

  addCandidate({ id, actorUid, candidateId, candidate }) {
    const row = this.sql.exec("SELECT * FROM sessions WHERE id = ?", id).toArray()[0];
    if (!row || row.expires_at <= Date.now()) return reply({ error: "session_expired" }, 410);
    if (![row.sender_uid, row.receiver_uid].includes(actorUid)) return reply({ error: "not_participant" }, 403);
    if (!['accepted', 'connecting'].includes(row.state)) return reply({ error: "session_not_accepted" }, 409);
    if (!validText(candidateId, 64) || !validText(candidate, 1024)) return reply({ error: "invalid_candidate" }, 400);
    const duplicate = this.sql.exec("SELECT candidate_id FROM candidates WHERE session_id = ? AND device_uid = ? AND candidate_id = ?", id, actorUid, candidateId).toArray()[0];
    if (duplicate) return reply({ ok: true, duplicate: true });
    const count = this.sql.exec("SELECT COUNT(*) AS amount FROM candidates WHERE session_id = ? AND device_uid = ?", id, actorUid).toArray()[0].amount;
    if (count >= 16) return reply({ error: "candidate_limit" }, 429);
    try { this.sql.exec("INSERT INTO candidates(session_id, device_uid, candidate_id, value) VALUES (?, ?, ?, ?)", id, actorUid, candidateId, candidate); }
    catch { return reply({ ok: true, duplicate: true }); }
    return reply({ ok: true, peerUid: actorUid === row.sender_uid ? row.receiver_uid : row.sender_uid });
  }

  async iceRestart({ id, actorUid, restartId, phase, descriptionDigest }) {
    const session = this.sql.exec("SELECT * FROM sessions WHERE id = ?", id).toArray()[0];
    if (!session || session.expires_at <= Date.now()) return reply({ error: "session_expired" }, 410);
    if (![session.sender_uid, session.receiver_uid].includes(actorUid)) return reply({ error: "not_participant" }, 403);
    if (!["accepted", "connecting"].includes(session.state)) return reply({ error: "session_not_accepted" }, 409);
    if (!validUuid(restartId) || !["offer", "answer"].includes(phase)
        || !/^[0-9a-f]{64}$/u.test(descriptionDigest ?? "")) return reply({ error: "invalid_ice_restart" }, 400);
    const current = this.sql.exec("SELECT * FROM ice_restarts WHERE session_id = ? AND restart_id = ?", id, restartId).toArray()[0];
    if (phase === "offer") {
      if (current) {
        if (current.initiator_uid !== actorUid) return reply({ error: "restart_replay" }, 409);
        if (current.offer_digest !== descriptionDigest) return reply({ error: "restart_replay" }, 409);
        return reply({ peerUid: actorUid === session.sender_uid ? session.receiver_uid : session.sender_uid,
          session, expiresAt: current.expires_at, duplicate: true });
      }
      const recent = this.sql.exec("SELECT COUNT(*) AS amount FROM ice_restarts WHERE session_id = ? AND initiator_uid = ? AND created_at > ?", id, actorUid, Date.now() - 60000).toArray()[0]?.amount ?? 0;
      if (recent >= 4) return reply({ error: "ice_restart_limit" }, 429);
      const expiresAt = Math.min(session.expires_at, Date.now() + 90000);
      this.sql.exec("INSERT INTO ice_restarts(session_id, restart_id, initiator_uid, state, expires_at, created_at, offer_digest) VALUES (?, ?, ?, 'offered', ?, ?, ?)", id, restartId, actorUid, expiresAt, Date.now(), descriptionDigest);
      await this.scheduleCleanup(expiresAt + 1000);
      return reply({ peerUid: actorUid === session.sender_uid ? session.receiver_uid : session.sender_uid, session, expiresAt });
    }
    if (!current || current.expires_at <= Date.now()) return reply({ error: "session_expired" }, 410);
    if (current.initiator_uid === actorUid) return reply({ error: "restart_replay" }, 409);
    if (current.state === "answered") {
      if (current.answer_digest !== descriptionDigest) return reply({ error: "restart_replay" }, 409);
      return reply({ peerUid: current.initiator_uid, session, expiresAt: current.expires_at, duplicate: true });
    }
    this.sql.exec("UPDATE ice_restarts SET state = 'answered', answer_digest = ? WHERE session_id = ? AND restart_id = ? AND state = 'offered'", descriptionDigest, id, restartId);
    return reply({ peerUid: current.initiator_uid, session, expiresAt: current.expires_at });
  }

  readSession({ id }) {
    const row = this.sql.exec("SELECT * FROM sessions WHERE id = ?", id).toArray()[0];
    if (!row || row.expires_at <= Date.now()) return reply({ error: "session_expired" }, 410);
    return reply({ session: row });
  }
}

function validText(value, max) { return typeof value === "string" && value.length > 0 && value.length <= max; }
function validUuid(value) { return typeof value === "string" && /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/iu.test(value); }
function reply(value, status = 200) { return new Response(JSON.stringify({ ok: status < 400, ...value }), { status, headers: { "content-type": "application/json" } }); }
