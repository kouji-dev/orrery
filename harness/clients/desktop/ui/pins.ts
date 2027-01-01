// The folders' one order and their groups (decision 0223), what fits in the top bar, and which sessions each folder
// holds, as pure functions with no import (node runs them as they are, `pins.test.ts`). `sessions.ts` orders the folders
// drawn with `inOrder`; `rail.tsx` draws `groupsOf`; `topbar.tsx` draws what `stripFit` and `pinnedDrawn` say; `sessions.ts` keeps `groupByFolder`'s answer.

/** A folder tab's least width; past that it takes the width its name needs. */
export const TAB_W = 96;
/** A pinned tab in a crowded bar: its folder's plate and the pin. */
export const PIN_W = 48;
/** The Every folder button, at the strip's right end while it is crowded. */
export const MORE_W = 44;

type Placed = { pinned?: boolean; view?: string };
/** Where a folder is drawn: 0 a pinned one, 1 a pinned place, 2 another place, 3 the others. */
export const rankOf = (f: Placed): number => (f.view ? (f.pinned ? 1 : 2) : f.pinned ? 0 : 3);
/** The order folders are drawn in, in the sidebar, the top bar and every list: by rank, each in the order given. */
export const inOrder = <F extends Placed>(list: readonly F[]): F[] => [0, 1, 2, 3].flatMap((r) => list.filter((f) => rankOf(f) === r));

export interface Group<F> {
  /** `""`: a list with nothing pinned and no place has one group, with no name. */
  name: "Pinned" | "Apps" | "Others" | "";
  folders: F[];
}
/** The sidebar's groups, those with a row, of a `list` in order. `named`: the whole list has one to tell apart (`list` may be a filter's). */
export const groupsOf = <F extends Placed>(list: readonly F[], named: boolean): Group<F>[] =>
  (["Pinned", "Apps", "Others"] as const)
    .map((name) => ({ name: named ? name : ("" as const), folders: list.filter((f) => (f.view ? "Apps" : f.pinned ? "Pinned" : "Others") === name) }))
    .filter((g) => g.folders.length);

/** What a strip `room` points wide draws: how many of its pinned tabs, how many of the others, and from which of those. */
export interface Fit {
  /** The tabs at their full width do not fit: pinned tabs are `PIN_W` wide, and the Every folder button shows. */
  crowded: boolean;
  pinned: number;
  rest: number;
  /** The first of the others drawn: `first`, kept inside the list. */
  start: number;
}
/**
 * `pinned` pinned folders and `rest` others in `room` points, the others from `first` (the wheel's, and the folder in
 * front's). Crowded is decided from the full widths, so the bar never flips between its two forms. A room not measured
 * yet (0) draws everything.
 */
export function stripFit(room: number, pinned: number, rest: number, first: number): Fit {
  if (room <= 0 || (pinned + rest) * TAB_W <= room) return { crowded: false, pinned, rest, start: 0 };
  // One of the others keeps its room; with none, one pinned tab is drawn however small the strip.
  const p = Math.min(pinned, Math.max(rest ? 0 : 1, Math.floor((room - MORE_W - (rest ? TAB_W : 0)) / PIN_W)));
  const r = rest ? Math.min(rest, Math.max(1, Math.floor((room - MORE_W - p * PIN_W) / TAB_W))) : 0;
  return { crowded: true, pinned: p, rest: r, start: Math.max(0, Math.min(first, rest - r)) };
}

/** The `n` pinned folders drawn: the first ones, and the one in front in the last place when it would not be among them. */
export function pinnedDrawn(pinned: readonly string[], n: number, front: string | null): string[] {
  const out = pinned.slice(0, n);
  if (n > 0 && front !== null && pinned.includes(front) && !out.includes(front)) out[n - 1] = front;
  return out;
}

/** The folders of sessions: every row but a place's (`[[folders]] view`, a folder an extension fills). */
export const ofSessions = <F extends { view?: string }>(folders: readonly F[]): F[] => folders.filter((f) => !f.view);
/**
 * The folders drawn: those of sessions, and a place while its extension runs. `runs`: the pane kinds that may fill a
 * folder now (null: not known yet, so nothing is hidden).
 */
export const drawnOf = <F extends { view?: string }>(folders: readonly F[], runs: ReadonlySet<string> | null): F[] => folders.filter((f) => !f.view || !runs || runs.has(f.view));

/** Every session's folder and every folder's sessions, from one pass over the lists. */
export interface Grouped<S> {
  /** A session's folder, by its name. */
  of: Map<string, string>;
  /** A folder's sessions, in the list's order; a folder with none has no entry. */
  rows: Map<string, S[]>;
  /** The first folder of sessions ("" when there is none): where a name that is no session's goes. */
  first: string;
}
/**
 * The folder each session is in: its own, or the first one when it names none that exists (a session of a
 * workspace's file); never a place. Two sessions of one name go where the first of them does, as a look-up by name finds it.
 */
export function groupByFolder<S extends { name: string; folder?: string }>(folders: readonly { name: string; view?: string }[], sessions: readonly S[]): Grouped<S> {
  const own = ofSessions(folders);
  const known = new Set(own.map((f) => f.name));
  const first = own[0]?.name ?? "";
  const of = new Map<string, string>();
  const rows = new Map<string, S[]>();
  for (const s of sessions) if (!of.has(s.name)) of.set(s.name, s.folder && known.has(s.folder) ? s.folder : first);
  for (const s of sessions) {
    const f = of.get(s.name)!;
    const l = rows.get(f);
    if (l) l.push(s);
    else rows.set(f, [s]);
  }
  return { of, rows, first };
}

/** The host's words for a close of a pinned folder (`app/src/sessions.rs`; `pins.test.ts` reads them there), said here before anything is hidden. */
export const pinnedStays = (name: string) => `\`${name}\` is pinned, so its tab stays in the top bar: right-click it and press Unpin, then close it`;
