const MAX_SDP_BYTES = 20000;
const FINGERPRINT_LINE = /^a=fingerprint:sha-256 ((?:[0-9a-f]{2}:){31}[0-9a-f]{2})$/gimu;

export function normalizeWebRtcDescription(value, expectedType, expectedFingerprint) {
  if (!value || value.type !== expectedType || typeof value.sdp !== "string"
      || value.sdp.length < 64 || value.sdp.length > MAX_SDP_BYTES
      || new TextEncoder().encode(value.sdp).length > MAX_SDP_BYTES
      || !value.sdp.startsWith("v=0\r\n") || /[\u0000-\u0008\u000b\u000c\u000e-\u001f]/u.test(value.sdp)) return null;
  const fingerprints = [...value.sdp.matchAll(FINGERPRINT_LINE)].map((match) => match[1].replaceAll(":", "").toLowerCase());
  if (fingerprints.length < 1 || fingerprints.length > 8
      || fingerprints.some((fingerprint) => fingerprint !== expectedFingerprint.toLowerCase())) return null;
  if (!/^m=application \d+ UDP\/DTLS\/SCTP webrtc-datachannel\r?$/imu.test(value.sdp)
      || !/^a=sctp-port:\d+\r?$/imu.test(value.sdp)) return null;
  if (expectedType === "offer" && !/^a=setup:actpass\r?$/imu.test(value.sdp)) return null;
  if (expectedType === "answer" && !/^a=setup:(?:active|passive)\r?$/imu.test(value.sdp)) return null;
  return { type: expectedType, sdp: value.sdp };
}
