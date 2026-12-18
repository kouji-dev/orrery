// A view's button state (board `#feedback-asks` 04, `desk.self.status`) as one state machine, with no import (node
// runs it as it is, `pane-status.test.ts`): what the shell keeps per view, and what its button shows now. The host
// checked the value by type; `status-mark.tsx` holds one per view and draws it on the strip and the pane's buttons.

/** The ring shows only after this long loading: a fast read never flickers. */
export const RING_AFTER = 300;
/** Loading left on this long reads as failed, "no answer": a crashed extension never spins forever. */
export const NO_ANSWER = 30_000;

/** What a view sets, as the host passes it on. */
export type Status = { count: number } | { loading: true } | { failed: string } | null;

/** What the shell keeps for one view: the last count (kept through loading and failure), since when it loads, why it failed. */
export interface Kept {
  count?: number;
  since?: number;
  failed?: string;
}

/** What the button shows now: a count, the ring, a failure (with its count, or none: the mark alone), or nothing. */
export type Shown = { kind: "count"; n: number } | { kind: "ring" } | { kind: "failed"; n: number | null; why: string } | null;

/** A host frame's `status`, read again by shape (the host checked it; anything else is none). */
export function statusOf(v: unknown): Status {
  if (!v || typeof v !== "object") return null;
  const o = v as Record<string, unknown>;
  if (typeof o.count === "number" && Number.isInteger(o.count) && o.count >= 0) return { count: o.count };
  if (o.loading === true) return { loading: true };
  if (typeof o.failed === "string" && o.failed) return { failed: o.failed };
  return null;
}

/** The state after `s` at `now`: a count replaces all; loading keeps the count and when it began; failed keeps the count. */
export function next(was: Kept | undefined, s: Status, now: number): Kept | undefined {
  if (s === null) return undefined;
  if ("count" in s) return { count: s.count };
  if ("loading" in s) return { count: was?.count, since: was?.since ?? now };
  return { count: was?.count, failed: s.failed };
}

const failedOf = (count: number | undefined, why: string): Shown => ({ kind: "failed", n: count ? count : null, why });

/**
 * What the button shows at `now`; `shown`: the view itself is on screen, and then only loading shows (the ring). Under
 * `RING_AFTER` of loading it shows what it showed before.
 */
export function shownOf(k: Kept | undefined, now: number, shown: boolean): Shown {
  if (!k) return null;
  if (k.since !== undefined) {
    const t = now - k.since;
    if (t >= NO_ANSWER) return shown ? null : failedOf(k.count, "no answer");
    if (t >= RING_AFTER) return { kind: "ring" };
  }
  if (shown) return null;
  if (k.failed !== undefined) return failedOf(k.count, k.failed);
  return k.count ? { kind: "count", n: k.count } : null;
}

/** When what `k` shows changes by time alone (the ring at 300 ms, "no answer" at 30 s): a timer then; none when settled. */
export function wakeAt(k: Kept | undefined, now: number): number | undefined {
  if (k?.since === undefined) return undefined;
  if (now < k.since + RING_AFTER) return k.since + RING_AFTER;
  if (now < k.since + NO_ANSWER) return k.since + NO_ANSWER;
  return undefined;
}
