const DEFAULT_WEB_ORIGIN = "https://dosend.duongonixx.workers.dev";

export function allowedWebOrigin(request, env) {
  const origin = request.headers.get("origin");
  if (!origin || origin === "null") return null;
  const configured = typeof env.DOSEND_WEB_ORIGINS === "string"
    ? env.DOSEND_WEB_ORIGINS.split(",").map((value) => value.trim()).filter(Boolean)
    : [DEFAULT_WEB_ORIGIN];
  return configured.includes(origin) ? origin : null;
}

export function corsHeaders(request, env) {
  const origin = allowedWebOrigin(request, env);
  if (!origin) return {};
  return {
    "access-control-allow-origin": origin,
    "access-control-allow-methods": "GET, POST, DELETE, OPTIONS",
    "access-control-allow-headers": "authorization, content-type, x-dosend-device, x-dosend-nonce, x-dosend-time, x-dosend-signature",
    "access-control-max-age": "600",
    "vary": "Origin",
  };
}
