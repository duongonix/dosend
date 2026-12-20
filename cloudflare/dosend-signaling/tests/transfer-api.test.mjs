import test from "node:test";
import assert from "node:assert/strict";
import { createTransferRequest } from "../src/transfer-api.mjs";

const senderUid = "11111111-1111-4111-8111-111111111111";
const receiverUid = "22222222-2222-4222-8222-222222222222";
const fingerprint = "ab".repeat(32);
const offer = { type: "offer", sdp: "versioned test SDP" };

function createHarness(protocolVersion, receiverTransports = []) {
  const stateCalls = [];
  const delivered = [];
  const body = {
    requestId: "33333333-3333-4333-8333-333333333333",
    receiverUid,
    protocolVersion,
    senderName: "Browser peer",
    senderPlatform: "Web",
    itemCount: 1,
    totalSize: 1,
    requestExpiresAt: Date.now() + 60_000,
    items: [{ id: 1, name: "sample.txt", kind: "file", sizeBytes: 1, mimeType: "text/plain" }],
    ...(protocolVersion === 2
      ? { senderIce: { ufrag: "native-v2" } }
      : { senderSdp: offer }),
  };
  const h = {
    REQUEST_TTL_MS: 120_000,
    authenticateDevice: async () => ({
      deviceUid: senderUid,
      registration: { fingerprint, displayName: "Browser peer" },
      body,
    }),
    rateLimit: async () => true,
    validUuid: () => true,
    isDeviceUid: (uid) => uid === receiverUid,
    friendshipAllowed: async () => true,
    getDevice: async () => ({ deviceUid: receiverUid }),
    readPresence: async (env, uid) => uid === receiverUid
      ? { expiresAt: Date.now() + 60_000, transports: receiverTransports }
      : { candidates: [] },
    normalizeItems: (items) => items,
    normalizeIceDescription: (value) => value,
    normalizeWebRtcDescription: (value, type, expectedFingerprint) =>
      value?.type === type && expectedFingerprint === fingerprint ? value : null,
    normalizeCandidates: () => [],
    normalizeDisplayName: (value) => value,
    stateCall: async (env, objectId, path, payload) => {
      stateCalls.push({ objectId, path, payload });
      return { ok: true, created: true };
    },
    deliverEvent: async (env, uid, event) => {
      delivered.push({ uid, event });
      return { error: null };
    },
    fail: (error, status) => Response.json({ error }, { status }),
    jsonResponse: (value, status = 200) => Response.json(value, { status }),
    statusFor: () => 500,
  };
  return { body, delivered, h, stateCalls };
}

async function createRequest(h) {
  return createTransferRequest(
    new Request("https://local.test/v1/requests", { method: "POST" }),
    {},
    h,
  );
}

test("native version 2 requests retain ICE signaling when the peer has no WebRTC capability", async () => {
  const { delivered, h } = createHarness(2);
  const response = await createRequest(h);
  assert.equal(response.status, 201);
  assert.deepEqual(delivered[0].event.senderIce, { ufrag: "native-v2" });
  assert.equal(delivered[0].event.senderSdp, undefined);
});

test("version 3 WebRTC requests are refused when a native peer lacks the advertised adapter", async () => {
  const { h, stateCalls } = createHarness(3);
  const response = await createRequest(h);
  assert.equal(response.status, 409);
  assert.deepEqual(await response.json(), { error: "unsupported_transport" });
  assert.equal(stateCalls.length, 0);
});

test("version 3 WebRTC requests use SDP only for peers advertising the DataChannel transport", async () => {
  const { delivered, h } = createHarness(3, ["webrtc-datachannel-v1"]);
  const response = await createRequest(h);
  assert.equal(response.status, 201, await response.clone().text());
  assert.deepEqual(delivered[0].event.senderSdp, offer);
  assert.equal(delivered[0].event.senderIce, undefined);
});
