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

/** The app needs a signed-in person; anyone else goes to sign in, and comes back. */
export const signedIn: CanMatchFn = async (_route, segments): Promise<boolean | UrlTree> => {
  const store = inject(CloudStore);
  const router = inject(Router);
  const here = "/" + segments.map((s) => s.path).join("/");
  try {
    const me = store.me() ?? (await store.loadMe());
    if (!me) return router.createUrlTree(["/sign-in"], here !== "/" ? { queryParams: { next: here } } : {});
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
