/*
 * Orrery Cloud's service worker: the app shell, so the installed PWA opens to
 * its boot screen without the network (platform plan 06).
 *
 * - Navigations: network first, the cached index.html when offline.
 * - Hashed bundles, fonts, icons: cache first (a new build has new names).
 * - Never cached: /api/ (accounts, config, keys) and /relay/ (the session
 *   stream). The control plane and the relay are always live.
 *
 * Web Push (plan 06) lands here too once the server sends real pushes; today
 * cloud/server logs them (`LogPush`).
 */
const CACHE = "orrery-cloud-v1";
const SHELL = ["/", "/index.html", "/manifest.webmanifest", "/icons/orrery.svg", "/icons/orrery-192.png"];

self.addEventListener("install", (event) => {
  event.waitUntil(caches.open(CACHE).then((c) => c.addAll(SHELL)).then(() => self.skipWaiting()));
});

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
  if (req.method !== "GET") return;
  const url = new URL(req.url);
  if (url.origin === self.location.origin && (url.pathname.startsWith("/api/") || url.pathname.startsWith("/relay/"))) return;

  if (req.mode === "navigate") {
    event.respondWith(
      fetch(req)
        .then((res) => {
          const copy = res.clone();
          caches.open(CACHE).then((c) => c.put("/index.html", copy));
          return res;
        })
        .catch(() => caches.match("/index.html")),
    );
    return;
  }

  event.respondWith(
    caches.match(req).then(
      (hit) =>
        hit ||
        fetch(req).then((res) => {
          if (res.ok && (url.origin === self.location.origin || url.hostname.endsWith("gstatic.com") || url.hostname.endsWith("googleapis.com"))) {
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
  const body = data.kind === "done" ? `${data.session_id ?? "A session"} finished` : data.kind === "failed" ? `${data.session_id ?? "A session"} failed` : `${data.session_id ?? "A session"} needs you`;
  const url = data.machine_id && data.session_id ? `/sessions/${data.machine_id}/${data.session_id}?review=1` : "/sessions";
  event.waitUntil(self.registration.showNotification(title, { body, icon: "/icons/orrery-192.png", data: { url } }));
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
