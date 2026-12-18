// A view's button state under node, no dependency: `node --test harness/clients/desktop/ui/pane-status.test.ts`
// (node 22.18+ strips the types).
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { NO_ANSWER, RING_AFTER, next, shownOf, statusOf, wakeAt, type Kept } from "./pane-status.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
};

test("Pane status: a count shows, 0 shows nothing, and nothing while the view is shown", () => {
  eq(shownOf(next(undefined, { count: 3 }, 0), 0, false), { kind: "count", n: 3 }, "3");
  eq(shownOf(next(undefined, { count: 0 }, 0), 0, false), null, "0 hides");
  eq(shownOf(next(undefined, { count: 3 }, 0), 0, true), null, "hidden while shown");
  eq(shownOf(next({ count: 3 }, null, 0), 0, false), null, "null clears");
});

test("Pane status: the ring only after 300 ms, the count kept and given back by the next count", () => {
  const k = next({ count: 5 }, { loading: true }, 1000) as Kept;
  eq(shownOf(k, 1000 + RING_AFTER - 1, false), { kind: "count", n: 5 }, "before 300 ms: what showed before");
  eq(shownOf(k, 1000 + RING_AFTER, false), { kind: "ring" }, "the ring");
  eq(shownOf(k, 1000 + RING_AFTER, true), { kind: "ring" }, "loading shows while the view is shown");
  eq(next(k, { loading: true }, 5000)?.since, 1000, "loading again keeps when it began");
  eq(shownOf(next(k, { count: 7 }, 2000), 2000, false), { kind: "count", n: 7 }, "a count ends loading");
});

test("Pane status: loading left on 30 s reads as failed, no answer, with its count", () => {
  const k = next({ count: 2 }, { loading: true }, 0) as Kept;
  eq(shownOf(k, NO_ANSWER, false), { kind: "failed", n: 2, why: "no answer" }, "no answer");
  eq(shownOf(next(undefined, { loading: true }, 0), NO_ANSWER, false), { kind: "failed", n: null, why: "no answer" }, "no count: the mark alone");
});

test("Pane status: failed keeps the count in the error colour, or the mark alone", () => {
  eq(shownOf(next({ count: 5 }, { failed: "git is not installed" }, 0), 0, false), { kind: "failed", n: 5, why: "git is not installed" }, "with count");
  eq(shownOf(next(undefined, { failed: "no" }, 0), 0, false), { kind: "failed", n: null, why: "no" }, "alone");
  eq(shownOf(next(undefined, { failed: "no" }, 0), 0, true), null, "hidden while shown");
});

test("Pane status: a timer only while loading, at 300 ms then 30 s", () => {
  eq(wakeAt({ count: 1 }, 0), undefined, "settled: no timer");
  eq(wakeAt(undefined, 0), undefined, "none: no timer");
  const k: Kept = { since: 100 };
  eq(wakeAt(k, 100), 100 + RING_AFTER, "the ring");
  eq(wakeAt(k, 100 + RING_AFTER), 100 + NO_ANSWER, "no answer");
  eq(wakeAt(k, 100 + NO_ANSWER), undefined, "then none");
});

test("Pane status: a host frame is read by shape; anything else is none", () => {
  eq(statusOf({ count: 3 }), { count: 3 }, "count");
  eq(statusOf({ loading: true }), { loading: true }, "loading");
  eq(statusOf({ failed: "x" }), { failed: "x" }, "failed");
  for (const bad of [null, 3, "x", { count: -1 }, { count: 1.5 }, { loading: false }, { failed: "" }]) eq(statusOf(bad), null, JSON.stringify(bad));
});
