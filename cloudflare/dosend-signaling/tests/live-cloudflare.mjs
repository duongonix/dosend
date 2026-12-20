import assert from "node:assert/strict";
import { createHash, randomBytes, randomUUID, webcrypto } from "node:crypto";
import { writeFileSync } from "node:fs";
import https from "node:https";
import { tmpdir } from "node:os";
import { join } from "node:path";

class TestSocket {
  buffer = Buffer.alloc(0);
  messages = [];
  waiters = [];
  constructor(socket) {
    this.socket = socket;
    socket.on("data", (chunk) => this.feed(chunk));
    socket.on("error", (error) => this.rejectWaiters(error));
    socket.on("close", () => this.rejectWaiters(new Error("websocket_closed")));
  }
  feed(chunk) {
    if (!chunk?.length) return;
    this.buffer = Buffer.concat([this.buffer, chunk]);
    while (this.buffer.length >= 2) {
      const opcode = this.buffer[0] & 0x0f;
      let length = this.buffer[1] & 0x7f;
      let offset = 2;
      if (length === 126) { if (this.buffer.length < 4) return; length = this.buffer.readUInt16BE(2); offset = 4; }
      else if (length === 127) { if (this.buffer.length < 10) return; const long = this.buffer.readBigUInt64BE(2); if (long > 16384n) throw new Error("websocket_frame_too_large"); length = Number(long); offset = 10; }
      if (length > 16384) throw new Error("websocket_frame_too_large");
      if (this.buffer.length < offset + length) return;
      const payload = this.buffer.subarray(offset, offset + length);
      this.buffer = this.buffer.subarray(offset + length);
      if (opcode === 1) {
        let value;
        try { value = JSON.parse(payload.toString("utf8")); } catch { continue; }
        const waiterIndex = this.waiters.findIndex((waiter) => waiter.predicate(value));
        if (waiterIndex >= 0) this.waiters.splice(waiterIndex, 1)[0].resolve(value);
        else this.messages.push(value);
      } else if (opcode === 8) this.socket.end();
    }
  }
  waitFor(predicate, timeoutMs = 10000) {
    const index = this.messages.findIndex(predicate);
    if (index >= 0) return Promise.resolve(this.messages.splice(index, 1)[0]);
    return new Promise((resolve, reject) => {
      const waiter = { predicate, resolve: (value) => { clearTimeout(timer); resolve(value); }, reject };
      const timer = setTimeout(() => { this.waiters = this.waiters.filter((entry) => entry !== waiter); reject(new Error("websocket_event_timeout")); }, timeoutMs);
      this.waiters.push(waiter);
    });
  }
  rejectWaiters(error) { for (const waiter of this.waiters.splice(0)) waiter.reject(error); }
  close() { this.socket.end(); }
}

const baseUrl = new URL(process.env.DOSEND_SIGNALLING_URL ?? "https://dosend-signaling.duongonixx.workers.dev");
if (!baseUrl.hostname.endsWith(".workers.dev")) throw new Error("test_endpoint_must_be_workers_dev");
const idsFile = process.env.DOSEND_TEST_UID_FILE ?? join(tmpdir(), "dosend-cloudflare-test-uids.json");
const devices = [await identity(), await identity()];
writeFileSync(idsFile, JSON.stringify(devices.map((device) => device.uid)), "utf8");
const sockets = [];
let passed = false;

try {
  for (const device of devices) await register(device);
  assert.notEqual(devices[0].registration.deviceId, devices[1].registration.deviceId);
  const invalid = await registrationChallenge(await identity());
  const bad = await post("/v1/device/register", {
    deviceUid: invalid.identity.uid,
    signature: Buffer.alloc(64).toString("hex"),
  });
  assert.equal(bad.status, 401, "bad registration proof must be rejected");
  devices.push(invalid.identity);
  writeFileSync(idsFile, JSON.stringify(devices.map((device) => device.uid)), "utf8");

  const [sender, receiver] = devices;
  await publishPresence(sender, 1);
  await publishPresence(receiver, 1);
  const unauthenticated = await fetch(new URL("/v1/friends", baseUrl));
  assert.equal(unauthenticated.status, 401, "friend list must require a device session");
  assert.equal((await signed(receiver, "GET", "/v1/friends", null, { uid: sender.uid })).status, 401,
    "a session must not authorize a different Dosend UID");
  const replayNonce = randomUUID();
  assert.equal((await signed(sender, "POST", "/v1/presence", presenceBody(2), { nonce: replayNonce })).status, 200);
  assert.equal((await signed(sender, "POST", "/v1/presence", presenceBody(2), { nonce: replayNonce })).status, 409,
    "signed request nonce replay must be rejected");

  const senderSocket = await openInbox(sender);
  const receiverSocket = await openInbox(receiver);
  sockets.push(senderSocket, receiverSocket);
  assert.equal((await receiverSocket.waitFor((event) => event.type === "connection.ready")).type, "connection.ready");
  assert.equal((await senderSocket.waitFor((event) => event.type === "connection.ready")).type, "connection.ready");

  const friendRequest = await signed(sender, "POST", "/v1/friends/request", {
    deviceId: receiver.registration.deviceId,
  });
  assert.equal(friendRequest.status, 201);
  const friendRequestBody = await friendRequest.json();
  const incoming = await receiverSocket.waitFor((event) => event.type === "event"
    && event.payload?.type === "friend_request");
  assert.equal(incoming.payload.requesterUid, sender.uid);
  await ack(receiver, incoming.payload.eventId);

  const decision = await signed(receiver, "POST", `/v1/friends/requests/${friendRequestBody.requestId}/decision`, { accepted: true });
  assert.equal(decision.status, 200);
  const accepted = await senderSocket.waitFor((event) => event.type === "event"
    && event.payload?.type === "friend_decision");
  assert.equal(accepted.payload.accepted, true);
  await ack(sender, accepted.payload.eventId);
  for (const device of [sender, receiver]) {
    const response = await signed(device, "GET", "/v1/friends", null);
    assert.equal(response.status, 200);
    assert.equal((await response.json()).friends.length, 1);
  }

  const requestId = randomUUID();
  const senderIce = {
    usernameFragment: "senderIce1234",
    password: "abcdefghijklmnopqrstuvwxzyABCDEF",
    candidates: ["1 1 udp 2130706431 198.51.100.20 53318 typ host"],
  };
  const receiverIce = {
    usernameFragment: "receiverIce1234",
    password: "zyxwvutsrqponmlkjihgfedcbaABCDEF",
    candidates: ["2 1 udp 2130706431 198.51.100.21 53319 typ host"],
  };
  const transfer = await signed(sender, "POST", "/v1/requests", {
    requestId, receiverUid: receiver.uid, senderName: "Isolated integration sender",
    senderPlatform: "Windows", protocolVersion: 2, itemCount: 1, totalSize: 9,
    requestExpiresAt: Date.now() + 90000,
    senderIce,
    items: [{ id: 1, name: "private-file-name.txt", kind: "file", sizeBytes: 9, mimeType: "text/plain" }],
  });
  assert.equal(transfer.status, 201);
  const transferEvent = await receiverSocket.waitFor((event) => event.type === "event"
    && event.payload?.type === "request" && event.payload?.id === requestId);
  assert.equal(transferEvent.payload.items[0].name, "Item 1");
  assert.equal(JSON.stringify(transferEvent).includes("private-file-name"), false);
  assert.equal(JSON.stringify(transferEvent).includes("fileContents"), false);
  await ack(receiver, transferEvent.payload.eventId);

  const acceptedTransfer = await signed(receiver, "POST", `/v1/requests/${requestId}/decision`, {
    accepted: true, receiverIce,
  });
  assert.equal(acceptedTransfer.status, 200);
  const transferDecision = await senderSocket.waitFor((event) => event.type === "event"
    && event.payload?.type === "accepted" && event.payload?.requestId === requestId);
  assert.equal(transferDecision.payload.receiverUid, receiver.uid);
  assert.deepEqual(transferDecision.payload.receiverIce, receiverIce);
  await ack(sender, transferDecision.payload.eventId);

  const restartId = randomUUID();
  const restartedSenderIce = {
    usernameFragment: "senderRestart123",
    password: "SenderRestartPass123456789",
    candidates: ["3 1 udp 2130706431 198.51.100.22 53320 typ host"],
  };
  const restartedReceiverIce = {
    usernameFragment: "receiverRestart123",
    password: "ReceiverRestartPass123456789",
    candidates: ["4 1 udp 2130706431 198.51.100.23 53321 typ host"],
  };
  const restartPath = `/v1/requests/${requestId}/ice/restart`;
  const restartOffer = { restartId, phase: "offer", ice: restartedSenderIce };
  const restartOfferResponse = await signed(sender, "POST", restartPath, restartOffer);
  assert.equal(restartOfferResponse.status, 200);
  const restartOfferEvent = await receiverSocket.waitFor((event) => event.type === "event"
    && event.payload?.type === "ice_restart_offer" && event.payload?.restartId === restartId);
  assert.equal(restartOfferEvent.payload.ice.usernameFragment, restartedSenderIce.usernameFragment);
  await ack(receiver, restartOfferEvent.payload.eventId);
  const repeatedOffer = await signed(sender, "POST", restartPath, restartOffer);
  assert.equal(repeatedOffer.status, 200);
  assert.equal((await repeatedOffer.json()).duplicate, true);
  assert.equal((await signed(receiver, "POST", restartPath, restartOffer)).status, 409,
    "the other participant cannot replay the offer phase");
  assert.equal((await signed(sender, "POST", restartPath, {
    ...restartOffer, ice: { ...restartedSenderIce, usernameFragment: "changedRestart123" },
  })).status, 409, "a restart ID cannot be rebound to new credentials");

  const restartAnswer = { restartId, phase: "answer", ice: restartedReceiverIce };
  const restartAnswerResponse = await signed(receiver, "POST", restartPath, restartAnswer);
  assert.equal(restartAnswerResponse.status, 200);
  const answerEvent = await senderSocket.waitFor((event) => event.type === "event"
    && event.payload?.type === "ice_restart_answer" && event.payload?.restartId === restartId);
  assert.equal(answerEvent.payload.ice.usernameFragment, restartedReceiverIce.usernameFragment);
  await ack(sender, answerEvent.payload.eventId);
  const repeatedAnswer = await signed(receiver, "POST", restartPath, restartAnswer);
  assert.equal(repeatedAnswer.status, 200);
  assert.equal((await repeatedAnswer.json()).duplicate, true);
  assert.equal((await signed(receiver, "POST", restartPath, {
    ...restartAnswer, ice: { ...restartedReceiverIce, usernameFragment: "changedReceiver123" },
  })).status, 409, "a restart ID cannot be rebound to changed answer credentials");

  const candidate = "candidate:2 1 UDP 1677729534 198.51.100.20 53318 typ srflx raddr 192.168.50.2 rport 53318";
  const candidateSent = await signed(sender, "POST", `/v1/requests/${requestId}/candidate`, {
    candidateId: randomUUID(), candidate,
  });
  assert.equal(candidateSent.status, 200);
  const candidateEvent = await receiverSocket.waitFor((event) => event.type === "event"
    && event.payload?.type === "candidate" && event.payload?.requestId === requestId);
  assert.equal(candidateEvent.payload.candidate, candidate);
  await ack(receiver, candidateEvent.payload.eventId);

  const expired = await signed(sender, "POST", "/v1/requests", {
    requestId: randomUUID(), receiverUid: receiver.uid, senderName: "Test", senderPlatform: "Windows",
    protocolVersion: 2, itemCount: 1, totalSize: 0, requestExpiresAt: Date.now() - 1,
    senderIce,
    items: [{ id: 1, name: "x.txt", kind: "file", sizeBytes: 0, mimeType: "text/plain" }],
  });
  assert.equal(expired.status, 400, "expired transfer metadata must be rejected");

  const oldToken = sender.token;
  const restored = await register(sender);
  sender.registration = restored.registration;
  sender.token = restored.token;
  assert.equal((await signed(sender, "GET", "/v1/friends", null, { token: oldToken })).status, 401,
    "device restore must revoke the previous opaque session");
  assert.equal((await signed(sender, "GET", "/v1/friends", null)).status, 200);
  passed = true;
  console.log(JSON.stringify({
    result: "passed",
     checks: ["independent registration", "public ID uniqueness", "invalid proof rejection", "session authorization", "UID impersonation rejection", "nonce replay rejection", "WebSocket delivery", "friend acceptance", "reciprocal friendship", "transfer request", "metadata redaction", "transfer acceptance", "ICE restart offer and answer", "ICE restart replay and participant rejection", "candidate signaling", "expired request rejection", "session revocation"],
    testUidCount: devices.length,
    cleanupUidFile: idsFile,
  }, null, 2));
} finally {
  for (const socket of sockets) socket.close();
  for (const device of devices) {
    if (device.token) await signed(device, "POST", "/v1/presence/stop", { sequence: 2 }).catch(() => {});
  }
  if (!passed) console.error(`Live test did not finish; temporary device UIDs saved at ${idsFile}`);
}

async function identity() {
  const pair = await webcrypto.subtle.generateKey({ name: "ECDSA", namedCurve: "P-256" }, true, ["sign", "verify"]);
  const publicKey = new Uint8Array(await webcrypto.subtle.exportKey("raw", pair.publicKey));
  return {
    uid: randomUUID(), pair, publicKey,
    fingerprint: hex(await webcrypto.subtle.digest("SHA-256", new TextEncoder().encode(`integration:${randomUUID()}`))),
  };
}

async function registrationChallenge(device) {
  const response = await post("/v1/device/challenge", {
    deviceUid: device.uid, publicKey: hex(device.publicKey), certificateFingerprint: device.fingerprint,
  });
  assert.equal(response.status, 200);
  return { identity: device, challenge: await response.json() };
}

async function register(device) {
  const { challenge } = await registrationChallenge(device);
  const signature = new Uint8Array(await webcrypto.subtle.sign(
    { name: "ECDSA", hash: "SHA-256" }, device.pair.privateKey, new TextEncoder().encode(challenge.signingText),
  ));
  const response = await post("/v1/device/register", { deviceUid: device.uid, signature: hex(signature) });
  assert.ok(response.status === 200 || response.status === 201);
  const result = await response.json();
  assert.equal(result.deviceUid, device.uid);
  assert.ok(result.accessToken);
  device.token = result.accessToken;
  device.registration = result;
  return { registration: result, token: result.accessToken };
}

async function publishPresence(device, sequence) {
  const response = await signed(device, "POST", "/v1/presence", presenceBody(sequence));
  assert.equal(response.status, 200);
}

function presenceBody(sequence) {
  return {
    sequence, displayName: "Isolated Cloudflare test",
    candidates: ["candidate:1 1 UDP 1677729534 198.51.100.20 53318 typ srflx raddr 192.168.50.2 rport 53318"],
  };
}

async function ack(device, eventId) {
  const response = await signed(device, "POST", "/v1/inbox/ack", { eventId });
  assert.equal(response.status, 200);
}

async function signed(device, method, path, value, overrides = {}) {
  const bytes = value === null ? new Uint8Array() : new TextEncoder().encode(JSON.stringify(value));
  const sentAt = Date.now();
  const nonce = overrides.nonce ?? randomUUID();
  const signatureText = `dosend-api-v1\n${method}\n${path}\n${sentAt}\n${nonce}\n${hex(await webcrypto.subtle.digest("SHA-256", bytes))}`;
  const signature = new Uint8Array(await webcrypto.subtle.sign(
    { name: "ECDSA", hash: "SHA-256" }, device.pair.privateKey, new TextEncoder().encode(signatureText),
  ));
  const headers = {
    authorization: `Bearer ${overrides.token ?? device.token}`,
    "x-dosend-device": overrides.uid ?? device.uid,
    "x-dosend-nonce": nonce,
    "x-dosend-time": String(sentAt),
    "x-dosend-signature": hex(signature),
  };
  if (value !== null) headers["content-type"] = "application/json";
  return fetch(new URL(path, baseUrl), { method, headers, body: bytes.length ? bytes : undefined });
}

async function post(path, value) {
  return fetch(new URL(path, baseUrl), {
    method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(value),
  });
}

async function openInbox(device) {
  const path = "/v1/inbox";
  const nonce = randomUUID();
  const sentAt = Date.now();
  const signatureText = `dosend-api-v1\nGET\n${path}\n${sentAt}\n${nonce}\n${hex(await webcrypto.subtle.digest("SHA-256", new Uint8Array()))}`;
  const signature = new Uint8Array(await webcrypto.subtle.sign(
    { name: "ECDSA", hash: "SHA-256" }, device.pair.privateKey, new TextEncoder().encode(signatureText),
  ));
  const key = randomBytes(16).toString("base64");
  const accept = createHash("sha1").update(`${key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11`).digest("base64");
  return new Promise((resolve, reject) => {
    const request = https.request(new URL(path, baseUrl), {
      method: "GET",
      headers: {
        connection: "Upgrade", upgrade: "websocket", "sec-websocket-version": "13", "sec-websocket-key": key,
        authorization: `Bearer ${device.token}`, "x-dosend-device": device.uid,
        "x-dosend-nonce": nonce, "x-dosend-time": String(sentAt), "x-dosend-signature": hex(signature),
      },
    });
    request.once("upgrade", (response, socket, head) => {
      if (response.statusCode !== 101 || response.headers["sec-websocket-accept"] !== accept) {
        socket.destroy(); reject(new Error("websocket_handshake_failed")); return;
      }
      const inbox = new TestSocket(socket);
      inbox.feed(head);
      resolve(inbox);
    });
    request.once("response", (response) => reject(new Error(`websocket_http_${response.statusCode}`)));
    request.once("error", reject);
    request.end();
  });
}

function hex(bytes) { return Buffer.from(bytes).toString("hex"); }
