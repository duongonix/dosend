export async function createTransferRequest(request, env, h) {
  const verified = await h.authenticateDevice(request, env);
  if (!(await h.rateLimit(env, `send:${verified.deviceUid}`, 10, 60000))) return h.fail("rate_limited", 429);
  const { receiverUid, requestId: id, protocolVersion, itemCount, requestExpiresAt, totalSize } = verified.body;
  if (!h.validUuid(id) || !h.isDeviceUid(receiverUid) || receiverUid === verified.deviceUid) return h.fail("invalid_transfer_metadata", 400);
  if (!(await h.friendshipAllowed(env, verified.deviceUid, receiverUid))) return h.fail("not_friends", 403);
  const receiver = await h.getDevice(env, receiverUid);
  const presence = await h.readPresence(env, receiverUid);
  const senderPresence = await h.readPresence(env, verified.deviceUid);
  if (!receiver || !presence || presence.expiresAt <= Date.now()) return h.fail("receiver_offline", 409);
  const items = h.normalizeItems(verified.body.items);
  const senderIce = protocolVersion === 2 ? h.normalizeIceDescription(verified.body.senderIce) : null;
  const senderSdp = protocolVersion === 3
    ? h.normalizeWebRtcDescription(verified.body.senderSdp, "offer", verified.registration.fingerprint) : null;
  if (!items || !(protocolVersion === 2 ? senderIce : protocolVersion === 3 && senderSdp)
      || itemCount !== items.length || !Number.isSafeInteger(requestExpiresAt)
      || requestExpiresAt <= Date.now() || !(totalSize === null || Number.isSafeInteger(totalSize) && totalSize >= 0)) {
    return h.fail("invalid_transfer_metadata", 400);
  }
  const measuredTotal = items.every((item) => item.sizeBytes !== null)
    ? items.reduce((sum, item) => sum + item.sizeBytes, 0) : null;
  if (totalSize !== measuredTotal) return h.fail("invalid_transfer_metadata", 400);
  if (protocolVersion === 3 && !presence.transports?.includes("webrtc-datachannel-v1")) return h.fail("unsupported_transport", 409);
  const expiresAt = Date.now() + h.REQUEST_TTL_MS;
  const receiverEventId = crypto.randomUUID();
  const metadata = {
    id, protocolVersion, senderUid: verified.deviceUid,
    senderName: verified.registration.displayName ?? "Dosend device",
    senderPlatform: h.normalizeDisplayName(verified.body.senderPlatform)?.slice(0, 32) || "Unknown",
    receiverUid, itemCount, totalSize, requestExpiresAt,
    senderFingerprint: verified.registration.fingerprint,
    senderCandidates: h.normalizeCandidates(senderPresence?.candidates),
    ...(protocolVersion === 2 ? { senderIce } : { senderSdp }),
    receiverEventId, items, expiresAt,
  };
  const created = await h.stateCall(env, `session:${id}`, "/internal/session/create", {
    id, senderUid: verified.deviceUid, receiverUid, payload: { receiverEventId, protocolVersion }, expiresAt,
  });
  if (!created.ok) return h.jsonResponse(created, h.statusFor(created.error));
  if (!created.created) return h.jsonResponse({ requestId: id, expiresAt: created.session.expires_at }, 200);
  const sent = await h.deliverEvent(env, receiverUid, { type: "request", eventId: receiverEventId, ...metadata });
  if (sent.error) {
    await h.stateCall(env, `session:${id}`, "/internal/session/cancel", { id, actorUid: verified.deviceUid });
    return h.fail(sent.error, h.statusFor(sent.error));
  }
  const activated = await h.stateCall(env, `session:${id}`, "/internal/session/activate", { id });
  if (!activated.ok) return h.jsonResponse(activated, h.statusFor(activated.error));
  return h.jsonResponse({ requestId: id, expiresAt }, 201);
}

export async function decideTransferRequest(request, env, path, h) {
  const verified = await h.authenticateDevice(request, env);
  const id = path.split("/")[3];
  const decision = verified.body.accepted === true ? "accept" : verified.body.accepted === false ? "reject" : "invalid";
  const stored = await h.stateCall(env, `session:${id}`, "/internal/session/read", { id });
  if (!stored.ok) return h.jsonResponse(stored, h.statusFor(stored.error));
  const sessionMetadata = JSON.parse(stored.session.payload);
  const version = sessionMetadata.protocolVersion ?? 2;
  const receiverIce = decision === "accept" && version === 2 ? h.normalizeIceDescription(verified.body.receiverIce) : null;
  const receiverSdp = decision === "accept" && version === 3
    ? h.normalizeWebRtcDescription(verified.body.receiverSdp, "answer", verified.registration.fingerprint) : null;
  if (decision === "invalid" || decision === "accept" && !(version === 2 ? receiverIce : version === 3 && receiverSdp)) {
    return h.fail(version === 3 ? "invalid_webrtc_description" : "invalid_ice_description", 400);
  }
  const result = await h.stateCall(env, `session:${id}`, "/internal/session/transition", { id, actorUid: verified.deviceUid, decision });
  if (!result.ok) return h.jsonResponse(result, h.statusFor(result.error));
  const session = result.session;
  const metadata = JSON.parse(session.payload);
  await h.clearEvent(env, session.receiver_uid, metadata.receiverEventId);
  await h.deliverEvent(env, session.sender_uid, {
    type: session.state, eventId: id, requestId: id,
    senderUid: session.sender_uid, receiverUid: session.receiver_uid,
    ...(session.state === "accepted" ? (version === 2 ? { receiverIce } : { receiverSdp }) : {}),
    expiresAt: Date.now() + h.REQUEST_TTL_MS,
  });
  return h.jsonResponse({ state: session.state });
}
