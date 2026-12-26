/*
 * Orrery Cloud's service worker: the app shell, so the installed PWA opens to
 * its boot screen without the network (platform plan 06).
 *
 * - Navigations: network first, the cached index.html when offline or when
 *   the server answers 5xx (a deploy). Only an ok page is kept.
 * - Hashed bundles, fonts, icons: cache first (a new build has new names).
 *   Install caches index.html and every script and stylesheet it names, so
 *   the first offline reload has the bundles even though the page that
 *   registered the worker fetched them before the worker controlled it; the
 *   page then posts `{type: "cache", urls}` with what else it loaded
 *   (state/pwa.ts), which the worker adds.
 * - Offline with nothing cached for a navigation: a small page that says so,
 *   never the browser's own error (decisions log 103).
 * - Never cached: /api/ (accounts, config, keys), /relay/ (the session
 *   stream) and /legal/ (the server's Terms/Privacy/Refunds pages). The
 *   control plane and the relay are always live.
 *
 * Web Push (plan 06): cloud/server sends `{kind, machine_id, session_id}`
 * (ids only, never the prompt); a tap opens the session with `?review=1`,
 * which puts a waiting consent in the bottom sheet.
 *
 * Registered as `/sw.js?dev=1` by the dev server: push only, no cache (the
 * dev bundles are not hashed, so a cache would serve stale code).
 */
const CACHE = "orrery-cloud-v4";
const DEV = new URL(self.location.href).searchParams.has("dev");
const SHELL = ["/", "/index.html", "/manifest.webmanifest", "/icons/orrery.svg", "/icons/orrery-192.png"];

self.addEventListener("install", (event) => {
  if (DEV) {
    event.waitUntil(self.skipWaiting());
    return;
  }
  event.waitUntil(
    caches
      .open(CACHE)
      .then(async (c) => {
        await c.addAll(SHELL);
        const html = await (await c.match("/index.html")).text();
        const named = [...html.matchAll(/(?:src|href)="([^"]+\.(?:js|css))"/g)].map((m) => new URL(m[1], self.location.origin).href);
        await Promise.all(named.filter(cacheable).map((u) => c.add(u).catch(() => undefined)));
      })
      .then(() => self.skipWaiting()),
  );
});

/** What the worker may keep: this origin's files (never /api/ or /relay/) and the web fonts. */
function cacheable(href) {
  let url;
  try {
    url = new URL(href);
  } catch {
    return false;
  }
  if (url.origin === self.location.origin) return !url.pathname.startsWith("/api/") && !url.pathname.startsWith("/relay/") && !url.pathname.endsWith("/sw.js");
  return url.protocol === "https:" && (url.hostname.endsWith("gstatic.com") || url.hostname.endsWith("googleapis.com"));
}

/* The page names what it loaded before the worker controlled it. */
self.addEventListener("message", (event) => {
  const msg = event.data;
  if (DEV || !msg || msg.type !== "cache" || !Array.isArray(msg.urls)) return;
  event.waitUntil(
    caches.open(CACHE).then((c) =>
      Promise.all(
        msg.urls
          .filter((u) => typeof u === "string" && cacheable(u))
          .map((u) => c.match(u).then((hit) => hit || c.add(u).catch(() => undefined))),
      ),
    ),
  );
});

const OFFLINE_PAGE = `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Offline · Orrery Cloud</title>
<style>:root{color-scheme:dark light}body{margin:0;min-height:100vh;display:grid;place-items:center;background:#121315;color:#dee0e2;font:15px/22px system-ui,sans-serif}
@media (prefers-color-scheme: light){body{background:#dedede;color:#3b3b3b}}main{max-width:320px;padding:24px}h1{font-size:17px;margin:0 0 8px;color:#d9a441}p{margin:0 0 8px;opacity:.85}</style></head>
<body><main role="status"><h1>You're offline</h1><p>Orrery Cloud has not been opened on this device with a connection yet, so nothing is saved here to show.</p><p>Connect and this page reloads on its own.</p></main>
<script>addEventListener("online",()=>location.reload())</script></body></html>`;

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) => Promise.all(keys.filter((k) => k !== CACHE).map((k) => caches.delete(k))))
      .then(() => self.clients.claim()),
  );
});

self.addEventListener("fetch", (event) => {
  const req = event.request;
  if (DEV || req.method !== "GET") return;
  const url = new URL(req.url);
  // /legal/* are the server's own pages, not the app: never cached, and never mistaken for index.html.
  if (url.origin === self.location.origin && (url.pathname.startsWith("/api/") || url.pathname.startsWith("/relay/") || url.pathname.startsWith("/legal/"))) return;

  if (req.mode === "navigate") {
    event.respondWith(
      fetch(req)
        .then((res) => {
          if (res.status >= 500) return caches.match("/index.html").then((hit) => hit || res);
          if (res.ok) {
            const copy = res.clone();
            caches.open(CACHE).then((c) => c.put("/index.html", copy));
          }
          return res;
        })
        .catch(() =>
          caches.match("/index.html").then((hit) => hit || new Response(OFFLINE_PAGE, { status: 503, headers: { "Content-Type": "text/html; charset=utf-8" } })),
        ),
    );
    return;
  }

  event.respondWith(
    caches.match(req).then(
      (hit) =>
        hit ||
        fetch(req).then((res) => {
          if (res.ok && cacheable(req.url)) {
            const copy = res.clone();
            caches.open(CACHE).then((c) => c.put(req, copy));
          }
          return res;
        }),
    ),
  );
});

/* A push from cloud/server's notify (ids only): show it, open the session on tap. */
self.addEventListener("push", (event) => {
  let data = {};
  try {
    data = event.data ? event.data.json() : {};
  } catch {
    data = {};
  }
  const title = "Orrery";
  // `session` may also come as "machine/session".
  let machine = data.machine_id;
  let session = data.session_id;
  if (!session && typeof data.session === "string") {
    const at = data.session.indexOf("/");
    if (at > 0) {
      machine = machine || data.session.slice(0, at);
      session = data.session.slice(at + 1);
    } else session = data.session;
  }
  const name = session || "A session";
  const body = data.kind === "done" ? `${name} finished` : data.kind === "failed" ? `${name} failed` : `${name} needs you`;
  const url = machine && session ? `/sessions/${encodeURIComponent(machine)}/${encodeURIComponent(session)}${data.kind === "done" || data.kind === "failed" ? "" : "?review=1"}` : "/sessions";
  event.waitUntil(
    self.registration.showNotification(title, { body, icon: "/icons/orrery-192.png", badge: "/icons/orrery-192.png", tag: session || "orrery", data: { url } }),
  );
});

self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  const url = (event.notification.data && event.notification.data.url) || "/sessions";
  event.waitUntil(
    self.clients.matchAll({ type: "window" }).then((wins) => {
      for (const w of wins) if ("focus" in w) return w.navigate(url).then((c) => c && c.focus());
      return self.clients.openWindow(url);
    }),
  );
});
