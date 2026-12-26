import { inject } from "@angular/core";
import { type CanMatchFn, Router, type UrlTree } from "@angular/router";

import { errorText } from "../api/cloud-api";
import { CloudStore } from "./cloud.store";

const NEXT = "orrery.cloud.next";

/** Keep where to go after the sign-in round trip (GitHub and the magic link land on `/`). */
export function rememberNext(next: string | undefined): void {
  try {
    if (next && next.startsWith("/") && !next.startsWith("//") && !next.includes("\\")) sessionStorage.setItem(NEXT, next);
  } catch {
    /* no storage */
  }
}

export function takeNext(): string | null {
  try {
    const v = sessionStorage.getItem(NEXT);
    sessionStorage.removeItem(NEXT);
    return v;
  } catch {
    return null;
  }
}

const ASKED = "orrery.cloud.sign-in-mail";
/** As long as the server keeps a sign-in mail (`MAGIC_TTL`). */
const ASKED_MS = 15 * 60_000;

export interface AskedMail {
  email: string;
  at: number;
}

/** The sign-in mail this browser asked for, or `null` to forget it. */
export function rememberAsked(email: string | null): void {
  try {
    if (email) localStorage.setItem(ASKED, JSON.stringify({ email, at: Date.now() }));
    else localStorage.removeItem(ASKED);
  } catch {
    /* no storage */
  }
}

/** The mail asked for in the last 15 minutes: its code can still be typed. */
export function askedMail(): AskedMail | null {
  try {
    const v = JSON.parse(localStorage.getItem(ASKED) ?? "null") as AskedMail | null;
    return v && typeof v.email === "string" && Date.now() - v.at < ASKED_MS ? v : null;
  } catch {
    return null;
  }
}

/** The app needs a signed-in person; anyone else goes to sign in, and comes back. */
export const signedIn: CanMatchFn = async (_route, segments): Promise<boolean | UrlTree> => {
  const store = inject(CloudStore);
  const router = inject(Router);
  // The whole address, query included: a pairing code and `?review=1` survive the sign-in.
  const nav = router.currentNavigation();
  const here = nav ? router.serializeUrl(nav.finalUrl ?? nav.extractedUrl) : "/" + segments.map((s) => s.path).join("/");
  try {
    const me = store.me() ?? (await store.loadMe());
    if (!me) return router.createUrlTree(["/sign-in"], here !== "/" ? { queryParams: { next: here } } : {});
    rememberAsked(null);
    const next = takeNext();
    if (next && next !== here) return router.parseUrl(next);
    return true;
  } catch (e) {
    // The API is down: let the shell draw its own "unreachable" state rather than bounce to sign-in.
    store.error.set(errorText(e));
    store.reachable.set(false);
    return true;
  }
};
