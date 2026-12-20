import { routeApi, safeError } from "./api.mjs";
import * as data from "./d1.mjs";
import { jsonResponse } from "./encoding.mjs";
import { corsHeaders } from "./origins.mjs";
import { SignalingState } from "./state.mjs";

export { SignalingState, safeError };

export default {
  async scheduled(_event, env, context) {
    context.waitUntil(data.cleanupExpired(env));
  },
  async fetch(request, env) {
    const cors = corsHeaders(request, env);
    if (request.method === "OPTIONS") return new Response(null, { status: 204, headers: cors });
    if (request.method === "GET" && new URL(request.url).pathname === "/healthz") {
      return jsonResponse({ service: "dosend-signaling", ready: Boolean(env.DB && env.STATE) }, 200, cors);
    }
    try {
      if (!env.DB || !env.STATE) return fail("backend_not_configured", 503, cors);
      const ip = request.headers.get("cf-connecting-ip") ?? "unknown";
      if (!(await rateLimit(env, `ip:${ip}`, 120, 60000))) return fail("rate_limited", 429, cors);
      const response = await routeApi(request, env, new URL(request.url));
      if (response.status === 101) return response;
      for (const [key, value] of Object.entries(cors)) response.headers.set(key, value);
      return response;
    } catch (error) {
      const code = safeError(error);
      console.error("signaling_request_failed", code);
      return fail(code, errorStatus(error), cors);
    }
  },
};

async function rateLimit(env, key, limit, windowMs) {
  // Keep each client/IP bucket on its own SQLite Durable Object instead of
  // serializing all public traffic through one global instance.
  const stub = env.STATE.get(env.STATE.idFromName(`rate:${key}`));
  const response = await stub.fetch("https://state/internal/rate", {
    method: "POST", headers: { "content-type": "application/json" },
    body: JSON.stringify({ key, limit, windowMs }),
  });
  const result = await response.json();
  return result.allowed === true;
}

function errorStatus(error) {
  if (["unauthorized", "invalid_device_proof"].includes(error?.message)) return 401;
  if (error?.message === "request_replay" || error?.message === "invalid_transition") return 409;
  if (error?.message === "rate_limited") return 429;
  if (error?.message === "body_too_large") return 413;
  if (error?.message === "invalid_json") return 400;
  if (error?.message === "device_not_registered") return 403;
  return 503;
}

function fail(error, status, headers = {}) {
  return jsonResponse({ error }, status, headers);
}
