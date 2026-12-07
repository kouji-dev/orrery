// Back / Forward through what was shown and focused, and the next session that needs you: the old ADE's
// nav-history and "next blocked", as pure moves with no import, so `nav.test.ts` runs them under node.
// `keybind.ts` keeps the history on the tabs' signals and runs the moves.

/** What was shown: a tab, and the pane with the keys in it (null for a file's or a view's tab). */
export type Spot = { tab: string; pane: string | null };
export type Hist = { list: Spot[]; at: number };
export const NO_HIST: Hist = { list: [], at: -1 };
export const CAP = 50;

/** One place: the same pane (it may have moved to another tab), or the same pane-less tab. */
export const same = (a: Spot | undefined, b: Spot | undefined) => !!a && !!b && (a.pane || b.pane ? a.pane === b.pane : a.tab === b.tab);

/** `s` shown: added after where the history is (what was ahead goes), never twice in a row, the oldest past CAP dropped. */
export function remember(h: Hist, s: Spot): Hist {
  if (same(h.list[h.at], s)) return h;
  const list = [...h.list.slice(0, h.at + 1), s].slice(-CAP);
  return { list, at: list.length - 1 };
}

/** One step back (-1) or forward (1), over what is closed or gone and over the place shown now; null at the end. */
export function travel(h: Hist, by: 1 | -1, alive: (s: Spot) => boolean): Hist | null {
  for (let i = h.at + by; i >= 0 && i < h.list.length; i += by) if (alive(h.list[i]) && !same(h.list[i], h.list[h.at])) return { list: h.list, at: i };
  return null;
}

/** The waiting session after `now` in `names`, around the end; the first when `now` is not waiting; null when none waits. */
export function nextAfter(names: string[], now: string | null): string | null {
  if (!names.length) return null;
  return names[(names.indexOf(now ?? "") + 1) % names.length];
}

/** Throws when a move goes wrong (`nav.test.ts`). */
export function selfCheckNav() {
  const eq = (a: unknown, b: unknown, what: string) => {
    if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} is not ${JSON.stringify(b)}`);
  };
  const p = (pane: string): Spot => ({ tab: `t-${pane}`, pane });
  const file: Spot = { tab: "f", pane: null };
  let h = [p("a"), p("b"), p("b"), file].reduce(remember, NO_HIST);
  eq(h.list.map((s) => s.pane ?? s.tab), ["a", "b", "f"], "no duplicate in a row");
  const all = () => true;
  const back = travel(h, -1, all)!;
  eq(back.at, 1, "back one");
  eq(travel(back, 1, all)!.at, 2, "forward again");
  eq(travel(h, 1, all), null, "nothing ahead");
  eq(travel({ list: h.list, at: 0 }, -1, all), null, "nothing behind");
  eq(travel(h, -1, (s) => s.pane !== "b")!.at, 0, "a closed entry is skipped");
  eq(travel(h, -1, (s) => s.pane === null), null, "everything behind closed");
  eq(remember(back, p("c")).list.map((s) => s.pane ?? s.tab), ["a", "b", "c"], "a new place drops what was ahead");
  eq(remember(back, { tab: "moved", pane: "b" }), back, "a pane moved to another tab is the same place");
  eq(travel({ list: [p("a"), p("b"), p("a")], at: 2 }, -1, (s) => s.pane !== "b"), null, "the place shown now is not a step");
  for (let i = 0; i < 60; i++) h = remember(h, p(String(i)));
  eq([h.list.length, h.at, h.list[0].pane], [CAP, CAP - 1, "10"], "capped at 50, the oldest dropped");
  eq(nextAfter([], "a"), null, "none waiting");
  eq(nextAfter(["a", "b", "c"], "b"), "c", "the next");
  eq(nextAfter(["a", "b", "c"], "c"), "a", "around the end");
  eq(nextAfter(["a", "b"], "x"), "a", "the first when the shown one does not wait");
  eq(nextAfter(["a", "b"], null), "a", "the first when nothing is shown");
}
