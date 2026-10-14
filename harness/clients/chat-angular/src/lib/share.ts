/**
 * Structural sharing for the chat's signals: a new value that equals the old
 * one, part by part, keeps the old parts' identity. Angular then skips what
 * did not change — an OnPush item whose input is the same object is not
 * checked — so a token streaming into the last message redraws that message,
 * not the transcript.
 *
 * Plain data only (what the store holds and the transcript builds: objects,
 * arrays, primitives). Anything else is taken as it comes.
 */

function plain(v: unknown): v is Record<string, unknown> {
  if (typeof v !== "object" || v === null || Array.isArray(v)) return false;
  const p = Object.getPrototypeOf(v);
  return p === Object.prototype || p === null;
}

/**
 * A copy of `next` that reuses every part of `prev` it equals. Always a copy
 * where it differs, so `next` may be mutated afterwards (the store mutates its
 * state in place) without touching the result.
 */
export function share<T>(prev: unknown, next: T): T {
  if (Array.isArray(next)) {
    const was = Array.isArray(prev) ? prev : null;
    let same = was !== null && was.length === next.length;
    const out = new Array(next.length);
    for (let i = 0; i < next.length; i += 1) {
      out[i] = share(was?.[i], next[i]);
      if (same && out[i] !== was![i]) same = false;
    }
    return (same ? was : out) as T;
  }
  if (plain(next)) {
    const was = plain(prev) ? prev : null;
    const keys = Object.keys(next);
    let same = was !== null && Object.keys(was).length === keys.length;
    const out: Record<string, unknown> = {};
    for (const k of keys) {
      const v = share(was?.[k], next[k]);
      out[k] = v;
      if (same && (!Object.prototype.hasOwnProperty.call(was, k) || was![k] !== v)) same = false;
    }
    return (same ? was : out) as T;
  }
  if (typeof next === "object" && next !== null && typeof structuredClone === "function") {
    // Not plain data (a Map, a Date): a copy, never shared.
    return structuredClone(next);
  }
  return next;
}

/** `share` for a list of keyed items: each new item is matched to the old one by `key`, not by position. */
export function shareByKey<T extends { key: string }>(prev: readonly T[], next: T[]): T[] {
  const old = new Map(prev.map((x) => [x.key, x]));
  let same = prev.length === next.length;
  const out = next.map((n, i) => {
    const p = old.get(n.key);
    const v = p === undefined ? n : share(p, n);
    if (same && v !== prev[i]) same = false;
    return v;
  });
  return same ? (prev as T[]) : out;
}

/** Whether two plain values are equal, part by part. */
export function sameData(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (Array.isArray(a)) {
    if (!Array.isArray(b) || a.length !== b.length) return false;
    for (let i = 0; i < a.length; i += 1) if (!sameData(a[i], b[i])) return false;
    return true;
  }
  if (plain(a) && plain(b)) {
    const ka = Object.keys(a);
    if (ka.length !== Object.keys(b).length) return false;
    for (const k of ka) if (!Object.prototype.hasOwnProperty.call(b, k) || !sameData(a[k], b[k])) return false;
    return true;
  }
  return false;
}
