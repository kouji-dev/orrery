// Pinned folders (`[[folders]] pinned`): the top bar's order and what fits in it, and which sessions each folder
// holds, as pure functions with no import (node runs them as they are, `pins.test.ts`). `tabs.ts` orders the bar with
// `pinnedFirst`; `topbar.tsx` draws what `stripFit` and `pinnedDrawn` say; `sessions.ts` keeps `groupByFolder`'s answer.

/** A folder tab's least width; past that it takes the width its name needs. */
export const TAB_W = 96;
/** A pinned tab in a crowded bar: its folder's plate and the pin. */
export const PIN_W = 48;
/** The Every folder button, at the strip's right end while it is crowded. */
export const MORE_W = 44;

/** The pinned ones, then the others, each group in the order given. */
export function pinnedFirst<T extends { pinned?: boolean }>(list: readonly T[]): T[] {
  return [...list.filter((f) => f.pinned), ...list.filter((f) => !f.pinned)];
}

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
