// The questions' queue under node, no dependency: `node --test harness/clients/desktop/ui/asking.test.ts`.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { queueOf, type Asked } from "./asking.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
};

type Q = Asked & { title: string };
/** The dialog: one question shown; yes and no clear it first, as `Confirm` does. */
function dialog() {
  let shown: Q | null = null;
  const ask = queueOf<Q>(() => shown, (q) => (shown = q));
  const yes = (ticked = false) => {
    const q = shown!;
    shown = null;
    q.act(ticked);
  };
  const no = () => {
    const q = shown!;
    shown = null;
    q.no?.();
  };
  return { ask, yes, no, title: () => shown?.title ?? null, stamped: () => shown?.since !== undefined };
}

test("Asking: a second question waits, and each caller hears its own answer", () => {
  const d = dialog();
  const heard: string[] = [];
  d.ask({ title: "first", act: () => heard.push("first yes"), no: () => heard.push("first no") });
  d.ask({ title: "second", act: () => heard.push("second yes"), no: () => heard.push("second no") });
  eq(d.title(), "first", "the first stays shown");
  d.no();
  eq([d.title(), heard], ["second", ["first no"]], "the second shows once the first is answered");
  d.yes();
  eq([d.title(), heard], [null, ["first no", "second yes"]], "both answered, nothing shown");
});

test("Asking: a question its answer asks comes after those already waiting", () => {
  const d = dialog();
  d.ask({ title: "a", act: () => d.ask({ title: "c", act: () => undefined }) });
  d.ask({ title: "b", act: () => undefined });
  d.yes();
  eq(d.title(), "b", "b was waiting first");
  d.yes();
  eq(d.title(), "c", "then c");
});

test("Asking: no handler, a no still moves on", () => {
  const d = dialog();
  d.ask({ title: "a", act: () => undefined });
  d.ask({ title: "b", act: () => undefined });
  d.no();
  eq(d.title(), "b", "b after a's no");
});

test("Asking: the tick reaches the caller, through a wait too (audit A18)", () => {
  const d = dialog();
  const heard: boolean[] = [];
  d.ask({ title: "a", act: (t) => heard.push(t) });
  d.ask({ title: "b", act: (t) => heard.push(t) });
  d.yes(false);
  d.yes(true);
  eq(heard, [false, true], "each yes passes its own tick");
});

test("Asking: only a caller's question, and one that waited, is stamped: the person's own takes their yes at once", () => {
  const d = dialog();
  d.ask({ title: "mine", act: () => undefined });
  eq(d.stamped(), false, "the person's own, shown at once");
  d.ask({ title: "next", act: () => undefined });
  d.yes();
  eq([d.title(), d.stamped()], ["next", true], "one that took its place");
  d.yes();
  d.ask({ title: "theirs", caller: true, act: () => undefined });
  eq(d.stamped(), true, "a caller's, shown at once");
});
