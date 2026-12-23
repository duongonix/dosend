import fs from "node:fs";
import { createPrivateKey, createPublicKey, timingSafeEqual } from "node:crypto";

const secret = process.env.DOSEND_UPDATE_SIGNING_KEY?.trim();
if (!secret) throw new Error("Configure DOSEND_UPDATE_SIGNING_KEY in repository Actions secrets");
let actual;
try {
  const seed = Buffer.from(secret, "base64");
  if (seed.length !== 32) throw new Error();
  const key = createPrivateKey({
    key: Buffer.concat([Buffer.from("302e020100300506032b657004220420", "hex"), seed]),
    format: "der", type: "pkcs8",
  });
  actual = createPublicKey(key).export({ format: "der", type: "spki" }).subarray(-32);
} catch {
  throw new Error("Invalid update signing key");
}
const expected = Buffer.from(JSON.parse(fs.readFileSync("nsh.json", "utf8")).updater.publicKey, "base64");
if (expected.length !== actual.length || !timingSafeEqual(expected, actual))
  throw new Error("Update signing key does not match nsh.json");
console.log("Update signing key matches the configured public key");
