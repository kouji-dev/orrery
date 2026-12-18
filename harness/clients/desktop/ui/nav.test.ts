// Back / Forward and next-waiting under node, no dependency: `node --test harness/clients/desktop/ui/nav.test.ts`
// (node 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { CAP, NO_HIST, nextAfter, remember, travel, type Spot } from "./nav.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} is not ${JSON.stringify(b)}`);
};
const p = (pane: string): Spot => ({ tab: `t-${pane}`, pane });
const file: Spot = { tab: "f", pane: null };
const all = () => true;
const hist = () => [p("a"), p("b"), p("b"), file].reduce(remember, NO_HIST);

test("Nav: history kept with no duplicate in a row", () => {
  eq(hist().list.map((s) => s.pane ?? s.tab), ["a", "b", "f"], "no duplicate in a row");
});

test("Nav: back and forward, closed entries skipped", () => {
  const h = hist();
  const back = travel(h, -1, all)!;
  eq(back.at, 1, "back one");
  eq(travel(back, 1, all)!.at, 2, "forward again");
  eq(travel(h, 1, all), null, "nothing ahead");
  eq(travel({ list: h.list, at: 0 }, -1, all), null, "nothing behind");
  eq(travel(h, -1, (s) => s.pane !== "b")!.at, 0, "a closed entry is skipped");
  eq(travel(h, -1, (s) => s.pane === null), null, "everything behind closed");
  eq(travel({ list: [p("a"), p("b"), p("a")], at: 2 }, -1, (s) => s.pane !== "b"), null, "the place shown now is not a step");
});

test("Nav: a new place drops what was ahead; a moved pane is the same place", () => {
  const back = travel(hist(), -1, all)!;
  eq(remember(back, p("c")).list.map((s) => s.pane ?? s.tab), ["a", "b", "c"], "a new place drops what was ahead");
  eq(remember(back, { tab: "moved", pane: "b" }), back, "a pane moved to another tab is the same place");
});

test("Nav: capped at 50, the oldest dropped", () => {
  let h = hist();
  for (let i = 0; i < 60; i++) h = remember(h, p(String(i)));
  eq([h.list.length, h.at, h.list[0].pane], [CAP, CAP - 1, "10"], "capped at 50, the oldest dropped");
});

test("Nav: the next session that waits", () => {
  eq(nextAfter([], "a"), null, "none waiting");
  eq(nextAfter(["a", "b", "c"], "b"), "c", "the next");
  eq(nextAfter(["a", "b", "c"], "c"), "a", "around the end");
  eq(nextAfter(["a", "b"], "x"), "a", "the first when the shown one does not wait");
  eq(nextAfter(["a", "b"], null), "a", "the first when nothing is shown");
});
