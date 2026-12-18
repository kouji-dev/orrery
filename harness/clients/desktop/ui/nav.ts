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
