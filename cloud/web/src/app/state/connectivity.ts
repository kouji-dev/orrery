import { Injectable, computed, inject, signal } from "@angular/core";

import { CloudStore } from "./cloud.store";

/**
 * Online or not, as the browser tells it (`navigator.onLine`, `online` /
 * `offline`), plus whether Orrery Cloud answered the last call. Back online,
 * it refreshes the store at once instead of waiting for the next poll, so
 * the app reconnects without a reload (platform plan 06; decisions log 103).
 * Session streams retry on their own (session-streams.ts).
 */
@Injectable({ providedIn: "root" })
export class Connectivity {
  private readonly store = inject(CloudStore);
  readonly online = signal(typeof navigator === "undefined" ? true : navigator.onLine !== false);

  /** What the offline notice says, or `null` when everything is live. */
  readonly notice = computed<{ title: string; asOf: string | null } | null>(() => {
    const offline = !this.online();
    if (!offline && this.store.reachable() && !this.store.stale()) return null;
    const at = this.store.syncedAt();
    return {
      title: offline ? "You're offline" : "Orrery Cloud is unreachable",
      asOf: at ? clock(at) : null,
    };
  });

  constructor() {
    if (typeof window === "undefined") return;
    window.addEventListener("offline", () => this.online.set(false));
    window.addEventListener("online", () => {
      this.online.set(true);
      void this.store.refresh();
    });
  }
}

/** `14:02` today, `12 Oct 14:02` before. */
export function clock(epochS: number, now = new Date()): string {
  const d = new Date(epochS * 1000);
  const hm = d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  return d.toDateString() === now.toDateString() ? hm : `${d.toLocaleDateString([], { day: "numeric", month: "short" })} ${hm}`;
}
