import { base64Url, decodeHex } from "./encoding.mjs";

export function createSessionToken() {
  return base64Url(crypto.getRandomValues(new Uint8Array(32)));
}

export async function verifyDeviceSignature(rawPublicKey, signatureText, message) {
  const publicKey = await crypto.subtle.importKey(
    "raw", rawPublicKey, { name: "ECDSA", namedCurve: "P-256" }, false, ["verify"],
  );
  const signature = decodeHex(signatureText, 64);
  return crypto.subtle.verify(
    { name: "ECDSA", hash: "SHA-256" }, publicKey, signature, new TextEncoder().encode(message),
  );
}
