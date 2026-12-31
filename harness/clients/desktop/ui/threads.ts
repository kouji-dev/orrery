// The rules of Comments (decision 0217, proposed; boards #comments-*), with no drawing and no imports, so node runs
// them as they are (`threads.test.ts`): what each session holds, the rows of the lists, the buttons' number, the words
// not written yet. The threads and their calls are `thread-store.ts`'s; `comments.tsx` draws them.

export type Place =
  | { file: string; lines?: [number, number]; side?: "new" | "old"; quote?: string; before?: string; after?: string; label?: string }
  | { view: string; at: string; label: string; quote?: string }
  | Record<string, never>;
export type By = { kind: "person" } | { kind: "agent"; session: string; name: string; agent: string } | { kind: "extension"; ext: string; title: string };
export interface Comment {
  id: string;
  by: By;
  via?: string;
  at: number;
  text: string;
  /** Held by Review before this version: nobody wrote down who typed it. */
  moved?: true;
  sent: { to: string; at: number }[];
}
export interface Thread {
  id: string;
  place: Place;
  state: "open" | "resolved";
  at: number;
  resolvedAt?: number;
  comments: Comment[];
}
/** One session's threads: `session` is its id, `listed` whether this window's list holds it. */
export interface Entry {
  session: string;
  name: string;
  listed: boolean;
  open: number;
  toSend: number;
  newest: number;
  threads: Thread[];
}
/** A session's file of comments that does not read; `why` names it. */
export interface Problem {
  path: string;
  why: string;
  fix: string;
}
/** Comments kept from before, of a session that is gone: their texts. */
export interface Left {
  name: string;
  comments: string[];
}
export type Filter = "open" | "send" | "resolved";

/** A comment its session has not had: yours or an extension's. An agent's own words need no sending. */
export const unsent = (c: Comment): boolean => c.by.kind !== "agent" && !c.sent.length;
/** What Send would take from it: nothing once it is resolved. */
export const toSendIn = (t: Thread): number => (t.state === "open" ? t.comments.filter(unsent).length : 0);
const newestIn = (t: Thread): number => t.comments.reduce((n, c) => Math.max(n, c.at), t.at);

/** The counts of a session's threads, the newest comment's first. */
export function entryOf(session: string, name: string, listed: boolean, threads: readonly Thread[]): Entry {
  const sorted = [...threads].sort((a, b) => newestIn(b) - newestIn(a));
  return {
    session,
    name,
    listed,
    open: sorted.filter((t) => t.state === "open").length,
    toSend: sorted.reduce((n, t) => n + toSendIn(t), 0),
    newest: sorted.length ? newestIn(sorted[0]) : 0,
    threads: sorted,
  };
}

/** The sessions with the newest comment first; one this window's list does not hold comes after every other. */
export const inOrder = (all: readonly Entry[]): Entry[] => [...all].sort((a, b) => Number(b.listed) - Number(a.listed) || b.newest - a.newest);

/** `threads.changed` taken in: what changed only; a session with no thread left goes. */
export function changed(all: readonly Entry[], session: string, threads: readonly Thread[], gone: readonly string[], who: { name: string; listed: boolean }): Entry[] {
  const was = all.find((e) => e.session === session);
  const out = new Set([...gone, ...threads.map((t) => t.id)]);
  const now = [...(was?.threads ?? []).filter((t) => !out.has(t.id)), ...threads];
  const rest = all.filter((e) => e.session !== session);
  return inOrder(now.length ? [...rest, entryOf(session, who.name, who.listed, now)] : rest);
}

/** A button's number: what waits to be sent, else what is open. One this window cannot send counts as open only. */
export function badge(all: readonly Entry[]): { n: number; send: boolean } {
  const send = all.reduce((n, e) => n + (e.listed ? e.toSend : 0), 0);
  return send ? { n: send, send: true } : { n: all.reduce((n, e) => n + e.open, 0), send: false };
}

export const passes = (t: Thread, f: Filter): boolean => (f === "resolved" ? t.state === "resolved" : f === "open" ? t.state === "open" : toSendIn(t) > 0);
/** Each filter's number, in threads. */
export function counts(all: readonly Entry[]): Record<Filter, number> {
  const n = (f: Filter) => all.reduce((k, e) => k + e.threads.filter((t) => passes(t, f)).length, 0);
  return { open: n("open"), send: n("send"), resolved: n("resolved") };
}

export type Row =
  | { k: "problem"; id: string; problem: Problem }
  | { k: "left"; id: string; left: Left }
  | { k: "apart"; id: string }
  | { k: "session"; id: string; e: Entry }
  | { k: "stopped"; id: string; e: Entry }
  | { k: "thread"; id: string; e: Entry; t: Thread };

/**
 * A list's rows. Every session's: what does not read and what has no session first, then one part a session, those not
 * in the list last. One session's (`only`): its threads, no part's head. `stopped`: Send is off, Start stands there.
 */
export function rowsOf(all: readonly Entry[], f: Filter, o: { only?: string; stopped: (e: Entry) => boolean; problems?: readonly Problem[]; left?: readonly Left[] }): Row[] {
  const out: Row[] = o.only
    ? []
    : [
        ...(o.problems ?? []).map((problem): Row => ({ k: "problem", id: `problem:${problem.path}`, problem })),
        ...(o.left ?? []).map((left): Row => ({ k: "left", id: `left:${left.name}`, left })),
      ];
  let apart = false;
  for (const e of inOrder(all)) {
    if (o.only && e.session !== o.only) continue;
    const threads = e.threads.filter((t) => passes(t, f));
    if (!threads.length) continue;
    if (!e.listed && !apart) {
      apart = true;
      out.push({ k: "apart", id: "apart" });
    }
    if (!o.only) out.push({ k: "session", id: `session:${e.session}`, e });
    if (e.listed && e.toSend && o.stopped(e)) out.push({ k: "stopped", id: `stopped:${e.session}`, e });
    for (const t of threads) out.push({ k: "thread", id: t.id, e, t });
  }
  return out;
}

const spot = (t: Thread): [string, number] => ("file" in t.place ? [String(t.place.file), t.place.lines?.[0] ?? 0] : ["", 0]);
/** The open thread after `last`, the session's own order: by file, then by line; after the last one, the first. */
export function nextOpen(all: readonly Entry[], last?: string): { session: string; thread: string } | null {
  const line = inOrder(all).flatMap((e) =>
    e.threads
      .filter((t) => t.state === "open")
      .sort((a, b) => spot(a)[0].localeCompare(spot(b)[0]) || spot(a)[1] - spot(b)[1])
      .map((t) => ({ session: e.session, thread: t.id })),
  );
  return line[(line.findIndex((x) => x.thread === last) + 1) % line.length] ?? null;
}

/** Words typed and not written, by where: they come back there, until the window closes. */
export class Drafts {
  private kept = new Map<string, string>();
  static at = (session: string, to: { thread: string } | { place: Place }): string => JSON.stringify([session, "thread" in to ? to.thread : spotKey(to.place)]);
  get = (key: string): string => this.kept.get(key) ?? "";
  set(key: string, text: string) {
    if (text) this.kept.set(key, text);
    else this.kept.delete(key);
  }
}
const spotKey = (p: Place): unknown => ("file" in p ? [p.file, p.side ?? "new", ...(p.lines ?? []), p.label ?? ""] : "at" in p ? [p.view, p.at] : []);

/**
 * One of the four colours of a session or an extension, picked from its id (ASCII) as the host picks it for the views
 * (`face` in `threads.rs`): FNV-1a's remainder by four, of which its last two bits are all that counts.
 */
export const toneOf = (id: string): 1 | 2 | 3 | 4 => (1 + [...id].reduce((h, c) => ((h ^ c.charCodeAt(0)) * 3) & 3, 1)) as 1 | 2 | 3 | 4;

export const plural = (n: number, one: string): string => `${n} ${one}${n === 1 ? "" : "s"}`;
/** The Send question's title: how many of how many. */
export const sendTitle = (name: string, taken: number, left: number): string => `Send ${left ? `${taken} of ${taken + left} comments` : plural(taken, "comment")} to ${name}?`;
export const sameIds = (a: readonly string[], b: readonly string[]): boolean => a.length === b.length && a.every((x, i) => x === b[i]);
