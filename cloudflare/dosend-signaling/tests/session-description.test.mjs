import test from "node:test";
import assert from "node:assert/strict";
import { normalizeWebRtcDescription } from "../src/session-description.mjs";

const fingerprint = "ab".repeat(32);
const sdp = (setup = "actpass", digest = fingerprint) => [
  "v=0", "o=- 1 1 IN IP4 0.0.0.0", "s=-", "t=0 0", "a=group:BUNDLE 0",
  "m=application 9 UDP/DTLS/SCTP webrtc-datachannel", "c=IN IP4 0.0.0.0",
  `a=fingerprint:sha-256 ${digest.match(/.{2}/gu).join(":")}`,
  `a=setup:${setup}`, "a=sctp-port:5000", "a=mid:0", "",
].join("\r\n");

test("WebRTC SDP is accepted only when type and DTLS certificate fingerprint match", () => {
  assert.deepEqual(normalizeWebRtcDescription({ type: "offer", sdp: sdp() }, "offer", fingerprint), { type: "offer", sdp: sdp() });
  assert.equal(normalizeWebRtcDescription({ type: "offer", sdp: sdp("actpass", "cd".repeat(32)) }, "offer", fingerprint), null);
  assert.equal(normalizeWebRtcDescription({ type: "answer", sdp: sdp("actpass") }, "answer", fingerprint), null);
	assert.deepEqual(normalizeWebRtcDescription({ type: "answer", sdp: sdp("active") }, "answer", fingerprint), { type: "answer", sdp: sdp("active") });
});

test("WebRTC SDP size, data-channel, and control-character limits are enforced", () => {
  assert.equal(normalizeWebRtcDescription({ type: "offer", sdp: `${sdp()}${"x".repeat(20000)}` }, "offer", fingerprint), null);
  assert.equal(normalizeWebRtcDescription({ type: "offer", sdp: sdp().replace("m=application", "m=audio") }, "offer", fingerprint), null);
  assert.equal(normalizeWebRtcDescription({ type: "offer", sdp: sdp().replace("a=setup:actpass", "a=setup:actpass\u0001") }, "offer", fingerprint), null);
});
