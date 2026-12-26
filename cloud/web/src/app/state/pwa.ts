import { Injectable, computed, inject, isDevMode, signal } from "@angular/core";

import { ApiError, CloudApi, errorText } from "../api/cloud-api";

/** Where this browser's push subscription stands. */
export type PushState = "unsupported" | "off" | "on" | "blocked" | "server-off" | "busy";

const SUB_KEY = "orrery.cloud.push-subscription";

/** `base64url` (VAPID public key) → bytes for `applicationServerKey`. */
export function vapidBytes(key: string): Uint8Array<ArrayBuffer> {
  const pad = "=".repeat((4 - (key.length % 4)) % 4);
  const b64 = (key + pad).replace(/-/g, "+").replace(/_/g, "/");
  const raw = atob(b64);
  const out = new Uint8Array(new ArrayBuffer(raw.length));
  for (let i = 0; i < raw.length; i += 1) out[i] = raw.charCodeAt(i);
  return out;
}

/** Whether a subscription was made with this VAPID key; one that does not say counts as yes. */
function sameKey(sub: PushSubscription, key: string): boolean {
  const had = sub.options?.applicationServerKey;
  if (!had) return true;
  const a = new Uint8Array(had);
  const b = vapidBytes(key);
  return a.length === b.length && a.every((x, i) => x === b[i]);
}

/** An iPhone or iPad (iPadOS calls itself a Mac, with a touch screen). */
export function isIos(ua: string, touchPoints: number): boolean {
  return /iPhone|iPad|iPod/.test(ua) || (/Macintosh/.test(ua) && touchPoints > 1);
}

/** The service worker: the shell cache and the `push` handler (public/sw.js). `?dev=1` turns the cache off. */
export function registerWorker(): Promise<ServiceWorkerRegistration> {
  return navigator.serviceWorker.register(isDevMode() ? "/sw.js?dev=1" : "/sw.js");
}

/**
 * Tell the worker what this page loaded before it controlled the page (lazy
 * chunks, fonts), so the next offline start has them too. The worker keeps
 * only this origin's files and the web fonts, never `/api/` or `/relay/`.
 */
export async function cacheLoaded(): Promise<void> {
  const reg = await navigator.serviceWorker.ready;
  const urls = performance.getEntriesByType("resource").map((e) => e.name);
  reg.active?.postMessage({ type: "cache", urls: [location.origin + "/index.html", ...urls] });
}

interface InstallPrompt extends Event {
  prompt(): Promise<void>;
  userChoice: Promise<{ outcome: "accepted" | "dismissed" }>;
}

/**
 * The PWA's two browser-side jobs (platform plan 06): Web Push for this
 * device, with the key from `GET /push/vapid`, and the install prompt.
 * A push carries ids only (`{kind, machine_id, session_id}`); tapping it
 * opens the session with `?review=1`, which puts a waiting consent in the
 * bottom sheet.
 */
@Injectable({ providedIn: "root" })
export class Pwa {
  private readonly api = inject(CloudApi);

  readonly push = signal<PushState>(Pwa.supported() ? "off" : "unsupported");
  readonly pushError = signal<string | null>(null);
  /** The browser offered to install the app (`beforeinstallprompt`). */
  readonly canInstall = signal(false);
  readonly installed = signal(typeof matchMedia === "function" && matchMedia("(display-mode: standalone)").matches);
  /** iOS never offers to install: the person adds it from the Share menu, and only then can it get pushes. */
  readonly iosInstall = computed(() => !this.installed() && typeof navigator !== "undefined" && isIos(navigator.userAgent, navigator.maxTouchPoints));
  private deferred: InstallPrompt | null = null;

  static supported(): boolean {
    return typeof navigator !== "undefined" && "serviceWorker" in navigator && typeof window !== "undefined" && "PushManager" in window && "Notification" in window;
  }

  constructor() {
    if (typeof window === "undefined") return;
    window.addEventListener("beforeinstallprompt", (e) => {
      e.preventDefault();
      this.deferred = e as InstallPrompt;
      this.canInstall.set(true);
    });
    window.addEventListener("appinstalled", () => {
      this.deferred = null;
      this.canInstall.set(false);
      this.installed.set(true);
    });
    void this.check();
  }

  async install(): Promise<boolean> {
    const p = this.deferred;
    if (!p) return false;
    await p.prompt();
    const { outcome } = await p.userChoice;
    this.deferred = null;
    this.canInstall.set(false);
    return outcome === "accepted";
  }

  /**
   * Whether this browser already has a live subscription. It is sent to the server again, so "On" is
   * true there too (a row removed, a new VAPID key); offline or signed out it stays as last known.
   */
  async check(): Promise<void> {
    if (!Pwa.supported()) return;
    if (Notification.permission === "denied") {
      this.push.set("blocked");
      return;
    }
    try {
      const reg = await navigator.serviceWorker.getRegistration();
      if (!reg || !this.storedId() || !(await reg.pushManager.getSubscription())) return;
      this.push.set("on");
      await this.register(reg, await this.api.vapidKey());
    } catch (e) {
      const passing = e instanceof ApiError && e.code !== "push_not_configured" && (e.status === 0 || e.status === 401 || e.status === 429 || e.status >= 500);
      if (passing) return;
      this.refused(e);
    }
  }

  /** This browser's subscription, made with the server's key, registered on the server. */
  private async register(reg: ServiceWorkerRegistration, key: string): Promise<void> {
    let sub = await reg.pushManager.getSubscription();
    if (sub && !sameKey(sub, key)) {
      await sub.unsubscribe();
      sub = null;
    }
    sub ??= await reg.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: vapidBytes(key) });
    const json = sub.toJSON() as { endpoint?: string; keys?: { p256dh?: string; auth?: string } };
    if (!json.endpoint || !json.keys?.p256dh || !json.keys.auth) throw new Error("the browser gave no push keys");
    const { id } = await this.api.pushSubscribe({ endpoint: json.endpoint, keys: { p256dh: json.keys.p256dh, auth: json.keys.auth } });
    this.store(id);
  }

  private refused(e: unknown): void {
    if (e instanceof ApiError && e.code === "push_not_configured") {
      this.push.set("server-off");
      this.pushError.set(e.message);
      return;
    }
    this.push.set("off");
    const why = errorText(e);
    this.pushError.set(
      /push service|AbortError|registration failed/i.test(why)
        ? `Could not turn on notifications: this browser has no push service (${why}). Use Chrome, Edge, Firefox or Safari outside a private window; on iOS, install the app first.`
        : `Could not turn on notifications: ${why}`,
    );
  }

  /** Ask permission, subscribe with the server's VAPID key, and register the subscription. */
  async enable(): Promise<void> {
    if (!Pwa.supported()) return;
    this.push.set("busy");
    this.pushError.set(null);
    try {
      const key = await this.api.vapidKey();
      const permission = await Notification.requestPermission();
      if (permission !== "granted") {
        this.push.set(permission === "denied" ? "blocked" : "off");
        return;
      }
      const reg = await registerWorker();
      await navigator.serviceWorker.ready;
      await this.register(reg, key);
      this.push.set("on");
    } catch (e) {
      this.refused(e);
    }
  }

  /** Stop pushes to this browser. Never throws: signing out goes on whatever the push service says. */
  async disable(): Promise<void> {
    if (!Pwa.supported()) return;
    this.push.set("busy");
    // The server first: a browser that cannot unsubscribe then has nobody sending to it.
    const id = this.storedId();
    if (id) await this.api.pushUnsubscribe(id).catch(() => undefined);
    this.store(null);
    try {
      const reg = await navigator.serviceWorker.getRegistration();
      await (await reg?.pushManager.getSubscription())?.unsubscribe();
    } catch {
      /* nothing sends to it any more */
    }
    this.push.set(Notification.permission === "denied" ? "blocked" : "off");
  }

  private storedId(): string | null {
    try {
      return localStorage.getItem(SUB_KEY);
    } catch {
      return null;
    }
  }

  private store(id: string | null): void {
    try {
      if (id) localStorage.setItem(SUB_KEY, id);
      else localStorage.removeItem(SUB_KEY);
    } catch {
      /* no storage */
    }
  }
}
