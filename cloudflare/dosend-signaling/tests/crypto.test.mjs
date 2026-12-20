import test from "node:test";
import assert from "node:assert/strict";
import { verifyDeviceSignature } from "../src/auth.mjs";
import { decodeBase64Url, decodeHex, isDeviceUid, sha256Hex, toHex } from "../src/encoding.mjs";

test("device proof verifies only for the bound P-256 key and exact message", async () => {
  const pair = await crypto.subtle.generateKey({ name: "ECDSA", namedCurve: "P-256" }, true, ["sign", "verify"]);
  const publicKey = new Uint8Array(await crypto.subtle.exportKey("raw", pair.publicKey));
  const message = "dosend-api-v1\nPOST\n/v1/presence\n123\nnonce\nbodyhash";
  const signature = new Uint8Array(await crypto.subtle.sign({ name: "ECDSA", hash: "SHA-256" }, pair.privateKey, new TextEncoder().encode(message)));
  assert.equal(publicKey.length, 65);
  assert.equal(signature.length, 64);
  assert.equal(await verifyDeviceSignature(publicKey, toHex(signature), message), true);
  assert.equal(await verifyDeviceSignature(publicKey, toHex(signature), `${message}!`), false);
});

test("bounded encoders reject malformed and oversized identity material", async () => {
  const value = new Uint8Array([0, 15, 128, 255]);
  assert.deepEqual(decodeHex(toHex(value)), value);
  assert.deepEqual(decodeBase64Url("AA-W_w"), new Uint8Array([0, 15, 150, 255]));
  assert.throws(() => decodeHex("zz"));
  assert.throws(() => decodeHex("00", 0));
  assert.equal(await sha256Hex(new TextEncoder().encode("abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
});

test("Dosend device identifiers require UUID syntax", () => {
  assert.equal(isDeviceUid("10e4a1cf-3d52-4cb8-92e7-2ebdb1a89320"), true);
  assert.equal(isDeviceUid("../../inboxes"), false);
});
