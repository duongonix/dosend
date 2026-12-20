import { createSessionToken, verifyDeviceSignature } from "./auth.mjs";
import * as data from "./d1.mjs";
import {
  base64Url, decodeHex, isDeviceUid, jsonResponse, readJson, sha256Hex,
} from "./encoding.mjs";
import { allowedWebOrigin } from "./origins.mjs";
import { displayDeviceId, generateDeviceId, normalizeDeviceId } from "./device-id.mjs";
import { normalizeWebRtcDescription } from "./session-description.mjs";
import { createTransferRequest, decideTransferRequest } from "./transfer-api.mjs";

const REQUEST_TTL_MS = 90000;
const PRESENCE_TTL_MS = 60000;
const SESSION_TTL_MS = 7 * 86400000;
const MAX_REQUEST_BYTES = 32768;

export async function routeApi(request, env, url) {
  const path = url.pathname;
  if (request.method === "POST" && path === "/v1/device/challenge") return beginRegistration(request, env);
  if (request.method === "POST" && path === "/v1/device/register") return finishRegistration(request, env);
  if (request.method === "POST" && path === "/v1/friends/request") return createFriendRequest(request, env);
  if (request.method === "POST" && /^\/v1\/friends\/requests\/[0-9a-f-]{36}\/decision$/iu.test(path)) return decideFriendRequest(request, env, path);
  if (request.method === "POST" && /^\/v1\/friends\/requests\/[0-9a-f-]{36}\/cancel$/iu.test(path)) return cancelFriendRequest(request, env, path);
  if (request.method === "GET" && path === "/v1/friends") return listFriends(request, env);
  if (request.method === "GET" && path === "/v1/friends/requests/incoming") return listRequests(request, env, "incoming");
  if (request.method === "GET" && path === "/v1/friends/requests/outgoing") return listRequests(request, env, "outgoing");
  if (request.method === "DELETE" && /^\/v1\/friends\/[0-9a-f-]{36}$/iu.test(path)) return removeFriend(request, env, path);
  if (request.method === "POST" && path === "/v1/blocks") return blockDevice(request, env, true);
  if (request.method === "POST" && path === "/v1/blocks/remove") return blockDevice(request, env, false);
  if (request.method === "POST" && path === "/v1/presence") return setPresence(request, env, true);
  if (request.method === "POST" && path === "/v1/presence/stop") return setPresence(request, env, false);
  if (request.method === "POST" && path === "/v1/inbox/ack") return acknowledgeInbox(request, env);
  if (request.method === "POST" && path === "/v1/inbox/ticket") return issueInboxTicket(request, env);
  if (request.method === "POST" && path === "/v1/requests") return createTransferRequest(request, env, transferContext());
  if (request.method === "POST" && /^\/v1\/requests\/[0-9a-f-]{36}\/cancel$/iu.test(path)) return cancelTransferRequest(request, env, path);
  if (request.method === "POST" && /^\/v1\/requests\/[0-9a-f-]{36}\/decision$/iu.test(path)) return decideTransferRequest(request, env, path, transferContext());
  if (request.method === "POST" && /^\/v1\/requests\/[0-9a-f-]{36}\/candidate$/iu.test(path)) return relayCandidate(request, env, path);
  if (request.method === "POST" && /^\/v1\/requests\/[0-9a-f-]{36}\/ice\/restart$/iu.test(path)) return relayIceRestart(request, env, path);
  if (request.method === "GET" && path === "/v1/inbox") return openInbox(request, env, url);
  return jsonResponse({ error: "not_found" }, 404);
}

async function beginRegistration(request, env) {
  const body = await readJson(request, 8192);
  if (!isDeviceUid(body.deviceUid) || typeof body.publicKey !== "string"
      || !/^[0-9a-f]{64}$/iu.test(body.certificateFingerprint ?? "")) return fail("invalid_registration", 400);
  const preferredDeviceId = body.preferredDeviceId === undefined || body.preferredDeviceId === null
    ? null : normalizeDeviceId(body.preferredDeviceId);
  if (body.preferredDeviceId != null && !preferredDeviceId) return fail("invalid_device_id", 400);
  const publicKey = decodeHex(body.publicKey, 65);
  if (publicKey.length !== 65) return fail("invalid_public_key", 400);
  await crypto.subtle.importKey("raw", publicKey, { name: "ECDSA", namedCurve: "P-256" }, false, ["verify"]);
  const keyHash = await sha256Hex(publicKey);
  const fingerprint = body.certificateFingerprint.toLowerCase();
  const existing = await data.getDevice(env, body.deviceUid);
  if (existing && (existing.keyHash !== keyHash || existing.publicKey !== body.publicKey.toLowerCase()
      || existing.fingerprint !== fingerprint)) return fail("identity_conflict", 409);
  if (!(await rateLimit(env, `challenge:${body.deviceUid}`, 10, 60000))) return fail("rate_limited", 429);
  const challenge = crypto.randomUUID();
  const expiresAt = Date.now() + 60000;
  const mode = existing ? "restore" : "claim";
  const stored = await stateCall(env, `device:${body.deviceUid}`, "/internal/challenge", {
    uid: body.deviceUid, authUid: body.deviceUid, publicKey: body.publicKey.toLowerCase(),
    keyHash, certificateFingerprint: fingerprint, preferredDeviceId, nonce: challenge, expiresAt, mode,
  });
  if (!stored.ok) throw new Error("state_unavailable");
  return jsonResponse({ challenge, expiresAt, keyHash, signingText: registrationText(body.deviceUid, keyHash, fingerprint, challenge, expiresAt) });
}

async function finishRegistration(request, env) {
  const body = await readJson(request, 8192);
  if (!isDeviceUid(body.deviceUid) || typeof body.signature !== "string") return fail("invalid_registration", 400);
  if (!(await rateLimit(env, `register:${body.deviceUid}`, 8, 60000))) return fail("rate_limited", 429);
  const consumed = await stateCall(env, `device:${body.deviceUid}`, "/internal/consume-challenge", {
    uid: body.deviceUid, authUid: body.deviceUid,
  });
  if (!consumed.ok) return jsonResponse(consumed, consumed.error === "challenge_expired" ? 410 : 400);
  const challenge = consumed.challenge;
  const signingText = registrationText(body.deviceUid, challenge.key_hash,
    challenge.certificate_fingerprint, challenge.nonce, challenge.expires_at);
  if (!(await verifyDeviceSignature(decodeHex(challenge.public_key, 65), body.signature, signingText))) {
    return fail("invalid_device_proof", 401);
  }
  const existing = await data.getDevice(env, body.deviceUid);
  if (existing && (existing.keyHash !== challenge.key_hash
      || existing.fingerprint !== challenge.certificate_fingerprint)) return fail("identity_conflict", 409);

  let claimed;
  const preferredDeviceId = challenge.preferred_device_id;
  const attempts = preferredDeviceId ? 1 : 8;
  for (let attempt = 0; attempt < attempts; attempt += 1) {
    claimed = await data.claimDevice(env, {
      uid: body.deviceUid, publicKey: challenge.public_key, keyHash: challenge.key_hash,
      fingerprint: challenge.certificate_fingerprint,
      deviceId: existing?.deviceId ?? preferredDeviceId ?? generateDeviceId(),
    });
    if (claimed.device || claimed.error !== "device_id_collision" || existing || preferredDeviceId) break;
  }
  if (!claimed?.device) return fail(claimed?.error ?? "registration_unavailable", claimed?.error === "identity_conflict" ? 409 : 503);
  await stateCall(env, `device:${body.deviceUid}`, "/internal/sockets/close", { code: 4001 });
  const accessToken = createSessionToken();
  const expiresAt = Date.now() + SESSION_TTL_MS;
  await data.revokeDeviceSessions(env, body.deviceUid);
  await data.issueSession(env, body.deviceUid, await sha256Hex(new TextEncoder().encode(accessToken)), expiresAt);
  const registration = claimed.device;
  return jsonResponse({
    registered: true, deviceUid: registration.uid, keyHash: registration.keyHash,
    certificateFingerprint: registration.fingerprint, deviceId: displayDeviceId(registration.deviceId),
    accessToken, expiresAt,
  }, claimed.created ? 201 : 200);
}

async function authenticateDevice(request, env, knownBody) {
  const uid = request.headers.get("x-dosend-device");
  const nonce = request.headers.get("x-dosend-nonce");
  const signature = request.headers.get("x-dosend-signature");
  const sentAt = Number(request.headers.get("x-dosend-time"));
  const token = /^Bearer ([A-Za-z0-9_-]{43})$/u.exec(request.headers.get("authorization") ?? "")?.[1];
  if (!isDeviceUid(uid) || !validUuid(nonce) || !token || typeof signature !== "string"
      || !Number.isSafeInteger(sentAt) || Math.abs(Date.now() - sentAt) > 60000) throw new Error("invalid_device_proof");
  const bytes = knownBody ?? new Uint8Array(await request.arrayBuffer());
  if (bytes.length > MAX_REQUEST_BYTES) throw new Error("body_too_large");
  const body = bytes.length ? parseBody(bytes) : {};
  const tokenHash = await sha256Hex(new TextEncoder().encode(token));
  const sessionExpiresAt = await data.validateSession(env, uid, tokenHash);
  if (!sessionExpiresAt) throw new Error("unauthorized");
  const registration = await data.getDevice(env, uid);
  if (!registration) throw new Error("device_not_registered");
  const signed = `dosend-api-v1\n${request.method}\n${new URL(request.url).pathname}\n${sentAt}\n${nonce}\n${await sha256Hex(bytes)}`;
  if (!(await verifyDeviceSignature(decodeHex(registration.publicKey, 65), signature, signed))) throw new Error("invalid_device_proof");
  const replay = await stateCall(env, `device:${uid}`, "/internal/replay", { nonce, expiresAt: sentAt + 120000 });
  if (!replay.ok) throw new Error(replay.error === "replay_detected" ? "request_replay" : replay.error ?? "request_replay");
  return { deviceUid: uid, registration, body, sessionExpiresAt };
}

async function setPresence(request, env, online) {
  const verified = await authenticateDevice(request, env);
  const { sequence } = verified.body;
  const candidates = online ? normalizeCandidates(verified.body.candidates) : [];
  const webRtcOnly = verified.body.protocolVersion === 3
    && Array.isArray(verified.body.transports) && verified.body.transports.includes("webrtc-datachannel-v1");
  if (!Number.isSafeInteger(sequence) || (online && (candidates.length > 8 || (!candidates.length && !webRtcOnly)))) return fail("invalid_presence", 400);
  const expiresAt = online ? Date.now() + PRESENCE_TTL_MS : Date.now();
  const displayName = online ? normalizeDisplayName(verified.body.displayName) : null;
  if (displayName && displayName !== verified.registration.displayName) await data.saveDeviceName(env, verified.deviceUid, displayName);
  const value = online ? {
    deviceUid: verified.deviceUid, displayName: displayName ?? verified.registration.displayName ?? "Dosend device",
    platform: ["android", "ios", "windows", "macos", "linux", "web"].includes(String(verified.body.platform).toLowerCase())
      ? String(verified.body.platform).toLowerCase() : null,
    candidates, expiresAt,
    ...(webRtcOnly ? { transports: ["webrtc-datachannel-v1"] } : {}),
  } : null;
  const result = await stateCall(env, `device:${verified.deviceUid}`, "/internal/presence", {
    uid: verified.deviceUid, authUid: verified.deviceUid, sequence, expiresAt, value, online,
  });
  if (!result.ok) return jsonResponse(result, 409);
  return jsonResponse({ online, expiresAt });
}

async function createFriendRequest(request, env) {
  const verified = await authenticateDevice(request, env);
  if (!(await rateLimit(env, `friend-request:${verified.deviceUid}`, 10, 60000))) return fail("rate_limited", 429);
  const deviceId = normalizeDeviceId(verified.body.deviceId);
  if (!deviceId) return fail("invalid_device_id", 400);
  const target = await data.getDeviceById(env, deviceId);
  if (!target || target.uid === verified.deviceUid) return fail("device_not_found", 404);
  const result = await data.createFriendRequest(env, crypto.randomUUID(), verified.deviceUid, target.uid, Date.now() + 7 * 86400000);
  if (result.error) return fail(result.error, statusFor(result.error));
  if (result.request.requester_uid !== verified.deviceUid) return fail("incoming_request_pending", 409);
  const event = {
    type: "friend_request", eventId: result.request.id, id: result.request.id,
    requesterUid: verified.deviceUid, recipientUid: target.uid,
    requesterDeviceId: displayDeviceId(verified.registration.deviceId),
    requesterName: verified.registration.displayName ?? "Dosend device",
    requesterKeyHash: verified.registration.keyHash,
    state: "pending", createdAt: result.request.created_at, expiresAt: result.request.expires_at,
  };
  await deliverEvent(env, target.uid, event);
  return jsonResponse({ requestId: result.request.id, state: result.request.state, expiresAt: result.request.expires_at }, result.duplicate ? 200 : 201);
}

async function decideFriendRequest(request, env, path) {
  const verified = await authenticateDevice(request, env);
  const id = path.split("/")[4];
  const accepted = verified.body.accepted;
  if (typeof accepted !== "boolean") return fail("invalid_friend_decision", 400);
  const result = await data.decideFriendRequest(env, id, verified.deviceUid, accepted);
  if (result.error) return fail(result.error, statusFor(result.error));
  const entry = result.request;
  const decision = {
    type: "friend_decision", eventId: id, requestId: id,
    accepted: entry.state === "accepted", expiresAt: Date.now() + REQUEST_TTL_MS,
  };
  await clearEvent(env, verified.deviceUid, id);
  await deliverEvent(env, entry.requester_uid, decision);
  return jsonResponse({ state: entry.state });
}

async function cancelFriendRequest(request, env, path) {
  const verified = await authenticateDevice(request, env);
  const id = path.split("/")[4];
  const result = await data.cancelFriendRequest(env, id, verified.deviceUid);
  if (result.error) return fail(result.error, statusFor(result.error));
  const entry = result.request;
  await clearEvent(env, entry.recipient_uid, id);
  await deliverEvent(env, entry.recipient_uid, {
    type: "friend_canceled", eventId: crypto.randomUUID(), requestId: id,
    senderUid: verified.deviceUid, expiresAt: Date.now() + REQUEST_TTL_MS,
  });
  return jsonResponse({ cancelled: true });
}

async function listFriends(request, env) {
  const verified = await authenticateDevice(request, env, new Uint8Array());
  if (!(await rateLimit(env, `friends-list:${verified.deviceUid}`, 30, 60000))) return fail("rate_limited", 429);
  const records = await data.listFriends(env, verified.deviceUid);
  const friends = await Promise.all(records.map(async (friend) => {
    const presence = await readPresence(env, friend.friend_uid);
    const online = Boolean(presence && presence.expiresAt > Date.now());
    return {
      deviceUid: friend.friend_uid, deviceId: displayDeviceId(friend.device_id),
      keyHash: friend.key_hash, certificateFingerprint: friend.certificate_fingerprint,
      candidates: online ? presence.candidates ?? [] : [],
      transports: online ? presence.transports ?? [] : [],
      platform: online ? presence.platform ?? "" : "",
      displayName: online ? presence.displayName : friend.display_name ?? "Dosend device",
      online, createdAt: friend.created_at,
    };
  }));
  return jsonResponse({ friends });
}

async function listRequests(request, env, direction) {
  const verified = await authenticateDevice(request, env, new Uint8Array());
  if (!(await rateLimit(env, `friend-list:${verified.deviceUid}`, 30, 60000))) return fail("rate_limited", 429);
  const records = await data.listFriendRequests(env, verified.deviceUid, direction);
  const requests = await Promise.all(records.map(async (entry) => {
    const peerUid = direction === "incoming" ? entry.requester_uid : entry.recipient_uid;
    const presence = await readPresence(env, peerUid);
    const online = Boolean(presence && presence.expiresAt > Date.now());
    return {
      id: entry.id, deviceUid: peerUid, deviceId: displayDeviceId(entry.device_id),
      displayName: online ? presence.displayName : entry.display_name ?? "Dosend device",
      online, state: entry.state, createdAt: entry.created_at, expiresAt: entry.expires_at,
    };
  }));
  return jsonResponse({ requests });
}

async function removeFriend(request, env, path) {
  const verified = await authenticateDevice(request, env, new Uint8Array());
  const friendUid = path.split("/")[3];
  if (!isDeviceUid(friendUid) || friendUid === verified.deviceUid) return fail("invalid_friend", 400);
  await data.removeFriend(env, verified.deviceUid, friendUid);
  await deliverEvent(env, friendUid, {
    type: "friend_removed", eventId: crypto.randomUUID(), deviceUid: verified.deviceUid,
    expiresAt: Date.now() + REQUEST_TTL_MS,
  });
  return jsonResponse({ removed: true });
}

async function blockDevice(request, env, blocked) {
  const verified = await authenticateDevice(request, env);
  const blockedUid = verified.body.blockedUid;
  if (!isDeviceUid(blockedUid) || blockedUid === verified.deviceUid) return fail("invalid_block", 400);
  const cancelled = await data.blockDevice(env, verified.deviceUid, blockedUid, blocked);
  for (const entry of cancelled) {
    await clearEvent(env, entry.recipient_uid, entry.id);
    await clearEvent(env, entry.requester_uid, entry.id);
  }
  if (blocked) {
    await deliverEvent(env, blockedUid, {
      type: "friend_blocked", eventId: crypto.randomUUID(), deviceUid: verified.deviceUid,
      expiresAt: Date.now() + REQUEST_TTL_MS,
    });
  }
  return jsonResponse({ blocked });
}

async function cancelTransferRequest(request, env, path) {
  const verified = await authenticateDevice(request, env);
  const id = path.split("/")[3];
  const result = await stateCall(env, `session:${id}`, "/internal/session/cancel", { id, actorUid: verified.deviceUid });
  if (!result.ok) return jsonResponse(result, statusFor(result.error));
  const metadata = JSON.parse(result.session.payload);
  await clearEvent(env, result.session.receiver_uid, metadata.receiverEventId);
  await deliverEvent(env, result.session.receiver_uid, {
    type: "cancelled", eventId: metadata.receiverEventId ?? crypto.randomUUID(),
    requestId: id, senderUid: result.session.sender_uid,
    receiverUid: result.session.receiver_uid, expiresAt: Date.now() + REQUEST_TTL_MS,
  });
  return jsonResponse({ cancelled: true, duplicate: result.duplicate === true });
}

async function relayCandidate(request, env, path) {
  const verified = await authenticateDevice(request, env);
  const id = path.split("/")[3];
  const { candidateId, candidate } = verified.body;
  if (!validCandidate(candidate)) return fail("invalid_candidate", 400);
  const result = await stateCall(env, `session:${id}`, "/internal/session/candidate", {
    id, actorUid: verified.deviceUid, candidateId, candidate,
  });
  if (!result.ok) return jsonResponse(result, statusFor(result.error));
  await deliverEvent(env, result.peerUid, {
    type: "candidate", eventId: crypto.randomUUID(), requestId: id, candidateId, candidate,
    expiresAt: Date.now() + REQUEST_TTL_MS,
  });
  return jsonResponse({ delivered: true });
}

async function relayIceRestart(request, env, path) {
  const verified = await authenticateDevice(request, env);
  if (!(await rateLimit(env, `ice-restart:${verified.deviceUid}`, 12, 60000))) return fail("rate_limited", 429);
  const id = path.split("/")[3];
  const { restartId, phase } = verified.body;
  const description = normalizeIceDescription(verified.body.ice);
  if (!validUuid(restartId) || !["offer", "answer"].includes(phase) || !description) {
    return fail("invalid_ice_description", 400);
  }
  const result = await stateCall(env, `session:${id}`, "/internal/session/ice-restart", {
    id, actorUid: verified.deviceUid, restartId, phase,
    descriptionDigest: await sha256Hex(new TextEncoder().encode(JSON.stringify(description))),
  });
  if (!result.ok) return jsonResponse(result, statusFor(result.error));
  const type = phase === "offer" ? "ice_restart_offer" : "ice_restart_answer";
  if (!result.duplicate) {
    await deliverEvent(env, result.peerUid, {
      type, eventId: crypto.randomUUID(), requestId: id, restartId, ice: description,
      expiresAt: result.expiresAt,
    });
  }
  return jsonResponse({ delivered: result.duplicate !== true, duplicate: result.duplicate === true });
}

async function issueInboxTicket(request, env) {
  if (!allowedWebOrigin(request, env)) return fail("origin_not_allowed", 403);
  const verified = await authenticateDevice(request, env);
  if (!(await rateLimit(env, `inbox-ticket:${verified.deviceUid}`, 30, 60000))) return fail("rate_limited", 429);
  const expiresAt = Math.min(Date.now() + 30000, verified.sessionExpiresAt);
  if (expiresAt <= Date.now()) return fail("unauthorized", 401);
  const ticket = base64Url(crypto.getRandomValues(new Uint8Array(32)));
  const ticketHash = await sha256Hex(new TextEncoder().encode(ticket));
  const ticketState = `inbox-ticket:${ticketHash.slice(0, 2)}`;
  const stored = await stateCall(env, ticketState, "/internal/inbox/ticket/issue", {
    uid: verified.deviceUid, ticketHash, expiresAt, sessionExpiresAt: verified.sessionExpiresAt,
  });
  if (!stored.ok) return fail("state_unavailable", 503);
  return jsonResponse({ ticket, expiresAt }, 201);
}

async function openInbox(request, env, url) {
  if (request.headers.get("upgrade")?.toLowerCase() !== "websocket") return fail("websocket_required", 426);
  const origin = request.headers.get("origin");
  let deviceUid;
  let sessionExpiresAt;
  if (origin || url.searchParams.has("ticket")) {
    if (!allowedWebOrigin(request, env)) return fail("origin_not_allowed", 403);
    const ticket = url.searchParams.get("ticket");
    if (!/^[A-Za-z0-9_-]{43}$/u.test(ticket ?? "")) return fail("invalid_ticket", 401);
    const ticketHash = await sha256Hex(new TextEncoder().encode(ticket));
    const consumed = await stateCall(env, `inbox-ticket:${ticketHash.slice(0, 2)}`, "/internal/inbox/ticket/consume", { ticketHash });
    if (!consumed.ok || consumed.expiresAt <= Date.now() || consumed.sessionExpiresAt <= Date.now()) return fail("invalid_ticket", 401);
    deviceUid = consumed.uid;
    sessionExpiresAt = consumed.sessionExpiresAt;
  } else {
    const verified = await authenticateDevice(request, env, new Uint8Array());
    deviceUid = verified.deviceUid;
    sessionExpiresAt = verified.sessionExpiresAt;
  }
  const events = await data.pendingEvents(env, deviceUid);
  for (const row of events) {
    let event;
    try { event = JSON.parse(row.payload); } catch { continue; }
    await stateCall(env, `device:${deviceUid}`, "/internal/event/enqueue", { event });
  }
  const stub = env.STATE.get(env.STATE.idFromName(`device:${deviceUid}`));
  const forwarded = new Request(
    `https://state/internal/websocket?uid=${encodeURIComponent(deviceUid)}&expiresAt=${sessionExpiresAt}`,
    request,
  );
  return stub.fetch(forwarded);
}

async function acknowledgeInbox(request, env) {
  const verified = await authenticateDevice(request, env);
  const eventId = verified.body.eventId;
  if (!validUuid(eventId)) return fail("invalid_event", 400);
  await data.acknowledgeEvent(env, verified.deviceUid, eventId);
  await stateCall(env, `device:${verified.deviceUid}`, "/internal/event/ack", { eventId });
  return jsonResponse({ acknowledged: true });
}

async function deliverEvent(env, uid, event) {
  if (!event?.eventId || !validUuid(event.eventId) || !Number.isSafeInteger(event.expiresAt)
      || event.expiresAt <= Date.now() || event.expiresAt > Date.now() + 7 * 86400000) return { error: "invalid_event" };
  const queued = await data.enqueueEvent(env, uid, event);
  if (queued.error) return queued;
  const pushed = await stateCall(env, `device:${uid}`, "/internal/event/enqueue", { event });
  return pushed.ok ? queued : { error: pushed.error ?? "event_delivery_unavailable" };
}

async function clearEvent(env, uid, eventId) {
  if (!uid || !validUuid(eventId)) return;
  await data.acknowledgeEvent(env, uid, eventId);
  await stateCall(env, `device:${uid}`, "/internal/event/ack", { eventId });
}

async function readPresence(env, uid) {
  const result = await stateCall(env, `device:${uid}`, "/internal/presence/read", { uid });
  return result.ok ? result.presence : null;
}

async function rateLimit(env, key, limit, windowMs) {
  const result = await stateCall(env, "rate:global", "/internal/rate", { key, limit, windowMs });
  return result.allowed === true;
}

async function stateCall(env, name, path, value) {
  const stub = env.STATE.get(env.STATE.idFromName(name));
  const response = await stub.fetch(`https://state${path}`, {
    method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(value),
  });
  try { return await response.json(); } catch { return { ok: false, error: "state_unavailable" }; }
}

function registrationText(uid, keyHash, fingerprint, nonce, expiresAt) {
  return `dosend-device-registration-v4\ndevice-registration\n${uid}\n${keyHash}\n${fingerprint}\n${nonce}\n${expiresAt}`;
}

function normalizeItems(items) {
  if (!Array.isArray(items) || items.length < 1 || items.length > 100) return null;
  const result = [];
  let total = 0;
  for (const [index, item] of items.entries()) {
    const size = item?.sizeBytes;
    const kind = item?.kind;
    if (!item || !Number.isSafeInteger(item.id) || item.id < 1
        || typeof item.name !== "string" || item.name.length < 1 || item.name.length > 384
        || item.name.startsWith("/") || item.name.endsWith("/")
        || item.name.split("/").some((part) => !part || part === "." || part === ".." || part.length > 255
          || /[\\:\u0000-\u001f<>"|?*]/u.test(part))
        || !["file", "directory", "image", "video", "audio", "document", "archive", "text", "unknown"].includes(kind)
        || !(size === null || Number.isSafeInteger(size) && size >= 0)
        || (size !== null && size > Number.MAX_SAFE_INTEGER - total)) return null;
    if (size !== null) total += size;
    result.push({ id: item.id, name: kind === "directory" ? "Folder" : `Item ${index + 1}`, kind, sizeBytes: size, mimeType: null });
  }
  return result;
}

function normalizeCandidates(value) {
  if (!Array.isArray(value)) return [];
  return value.slice(0, 8).filter((candidate) => typeof candidate === "string" && validCandidate(candidate));
}

function normalizeIceDescription(value) {
  if (!value || typeof value !== "object" || Array.isArray(value)) return null;
  const { usernameFragment, password, candidates } = value;
  if (typeof usernameFragment !== "string" || !/^[A-Za-z0-9]{4,256}$/u.test(usernameFragment)
      || typeof password !== "string" || !/^[A-Za-z0-9+/=]{22,256}$/u.test(password)
      || !Array.isArray(candidates) || candidates.length < 1 || candidates.length > 8) return null;
  const safeCandidates = candidates.filter(validIceCandidate);
  if (safeCandidates.length !== candidates.length) return null;
  return { usernameFragment, password, candidates: safeCandidates };
}

function validIceCandidate(value) {
  if (typeof value !== "string" || value.length > 1024 || /[\r\n\u0000]/u.test(value)) return false;
  const fields = value.trim().split(/\s+/u);
  if (fields.length < 8 || fields[1] !== "1" || !/^udp$/iu.test(fields[2])
      || !/^\d+$/u.test(fields[3]) || !/^\d{1,5}$/u.test(fields[5])
      || fields[6] !== "typ" || !["host", "srflx", "prflx"].includes(fields[7].toLowerCase())) return false;
  const port = Number(fields[5]);
  return port > 0 && port <= 65535 && /^[A-Fa-f0-9:.%_-]+$/u.test(fields[4]);
}

function validCandidate(value) {
  return typeof value === "string" && value.length <= 1024
    && /^candidate:\d+ \d+ UDP \d+ [A-Za-z0-9:.%_-]+ \d{1,5} typ srflx(?: .*)?$/iu.test(value);
}

function normalizeDisplayName(value) {
  if (typeof value !== "string") return null;
  const name = value.trim().replace(/[\u0000-\u001f]/gu, "").slice(0, 64);
  return name || null;
}

function parseBody(bytes) {
  try { return JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(bytes)); }
  catch { throw new Error("invalid_json"); }
}

function validUuid(value) {
  return typeof value === "string"
    && /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/iu.test(value);
}

function statusFor(error) {
  if (["invalid_registration", "invalid_public_key", "invalid_device_id", "invalid_friend", "invalid_block",
    "invalid_friend_decision", "invalid_transfer_metadata", "invalid_candidate", "invalid_event",
    "invalid_ice_description", "invalid_ice_restart", "invalid_webrtc_description"].includes(error)) return 400;
  if (["invalid_device_proof", "unauthorized"].includes(error)) return 401;
  if (["identity_conflict", "device_id_collision", "already_friends", "incoming_request_pending",
    "friend_request_decided", "receiver_offline", "session_conflict", "invalid_transition",
    "session_not_accepted", "restart_replay", "unsupported_transport"].includes(error)) return 409;
  if (["not_friend_request_recipient", "not_friend_request_sender", "not_receiver", "not_sender",
    "not_participant", "not_friends", "friend_blocked"].includes(error)) return 403;
  if (["challenge_expired", "session_expired", "friend_request_expired"].includes(error)) return 410;
  if (["rate_limited", "candidate_limit", "receiver_inbox_full", "ice_restart_limit"].includes(error)) return 429;
  if (error === "device_not_found") return 404;
  return 503;
}

function fail(error, status) { return jsonResponse({ error }, status); }

function transferContext() {
  return {
    REQUEST_TTL_MS, authenticateDevice, rateLimit, validUuid, isDeviceUid,
    friendshipAllowed: data.friendshipAllowed, getDevice: data.getDevice,
    readPresence, normalizeItems, normalizeIceDescription, normalizeWebRtcDescription,
    normalizeDisplayName, normalizeCandidates, stateCall, statusFor, jsonResponse,
    deliverEvent, clearEvent, fail,
  };
}

export function safeError(error) {
  const message = error?.message;
  const allowed = new Set([
    "unauthorized", "invalid_device_proof", "device_not_registered", "body_too_large", "invalid_json",
    "database_not_configured", "state_unavailable", "request_replay",
  ]);
  return allowed.has(message) ? message : "signaling_unavailable";
}
