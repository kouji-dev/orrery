// The dev server's proxy, shaped like production's Caddy (cloud/Caddyfile):
// `/relay/attach/<machine>/<session>` → the relay's `/client/<machine>/<session>`
// (the chat's WebSocket), `/api` and `/legal` → orrery-cloud. Ports from `CLOUD_PORT` and
// `RELAY_PORT` (dev:stack sets them; defaults 8787 and 8790).
const cloud = `http://127.0.0.1:${process.env.CLOUD_PORT ?? 8787}`;
const relay = `http://127.0.0.1:${process.env.RELAY_PORT ?? 8790}`;

export default {
  "/relay/attach": { target: relay, ws: true, secure: false, changeOrigin: true, pathRewrite: { "^/relay/attach": "/client" } },
  "/api": { target: cloud, secure: false, changeOrigin: false },
  "/legal": { target: cloud, secure: false },
  "/healthz": { target: cloud, secure: false },
  "/readyz": { target: cloud, secure: false },
};
