const ALPHABET = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const DEVICE_ID_PATTERN = /^[0-9A-HJKMNP-TV-Z]{8}$/u;

export function generateDeviceId() {
  const random = crypto.getRandomValues(new Uint8Array(5));
  let bits = 0;
  let value = 0;
  let compact = "";
  for (const byte of random) {
    value = (value << 8) | byte;
    bits += 8;
    while (bits >= 5) {
      bits -= 5;
      compact += ALPHABET[(value >>> bits) & 31];
    }
  }
  return compact;
}

export function normalizeDeviceId(value) {
  if (typeof value !== "string" || value.length > 16) return null;
  const compact = value.trim().toUpperCase().replaceAll("-", "");
  return DEVICE_ID_PATTERN.test(compact) ? compact : null;
}

export function displayDeviceId(value) {
  const compact = normalizeDeviceId(value);
  return compact ? `${compact.slice(0, 4)}-${compact.slice(4)}` : null;
}

export function isDeviceId(value) {
  return typeof value === "string" && DEVICE_ID_PATTERN.test(value);
}
