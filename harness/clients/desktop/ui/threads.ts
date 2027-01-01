// The rules of Comments (decisions 0217, 0218 and 0226, proposed; boards #comments-*), with no drawing and no imports, so node runs
// them as they are (`threads.test.ts`): what each session holds, the rows of the lists, the buttons' number, the words
// not written yet. The threads and their calls are `thread-store.ts`'s; `comments.tsx` draws them.

export type Place =
  | { file: string; lines?: [number, number]; side?: "new" | "old"; quote?: string; before?: string; after?: string; label?: string }
  | { view: string; at: string; label: string; quote?: string }
  | { file?: string; label?: string; picture: { id: string; x: number; y: number; n?: number } }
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
  /** An agent says it did what was asked. Its word: only the person resolves. */
  done?: true;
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
  rests: Rests;
}
/** Whether the agent of a session stopped, or waits with nothing to do, since `at`. */
export type Rests = (session: string, at: number) => boolean;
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
export const STOPPED = "the agent stopped";
const never: Rests = () => false;
/**
 * The tag of an open thread where it is the person's turn, until they write or resolve: its last word is an agent's, or
 * was sent to one that stopped without an answer. "": it is not.
 */
export function turnOf(t: Thread, rests: Rests = never): "" | "your turn" | "says it is done" | typeof STOPPED {
  const last = t.comments[t.comments.length - 1];
  if (t.state !== "open" || !last) return "";
  const sent = last.sent[last.sent.length - 1];
  if (sent) return rests(sent.to, sent.at) ? STOPPED : "";
  if (last.by.kind !== "agent") return "";
  return last.done ? "says it is done" : "your turn";
}
/** As `turnOf`, for the lists: "" where nothing can be done from this window, as its session is not in the list. */
export const turnIn = (e: { listed: boolean; rests?: Rests }, t: Thread): ReturnType<typeof turnOf> => (e.listed ? turnOf(t, e.rests) : "");

/** What a session did since this window saw it. */
export interface Run {
  /** Its mark (`markOf`). */
  state: string;
  /** It was at work since its last end. */
  worked: boolean;
  /** When it last came to rest, Unix ms. */
  ended?: number;
  /** It said no more than that it runs. */
  silent: boolean;
}
export type Runs = ReadonlyMap<string, Run>;
const GONE = ["stopped", "exited"];
/**
 * Takes in the sessions' marks at `at`; the same map when none changed. One seen for the first time at rest ended now,
 * since nobody saw when. `idle` and `running` are an end only after work (a turn stopped with Esc), never after a bell.
 */
export function followRuns(was: Runs, now: readonly { id: string; state: string }[], at: number): Runs {
  let same = was.size === now.length;
  const next = new Map<string, Run>();
  for (const { id, state } of now) {
    const old = was.get(id);
    if (old?.state === state) {
      next.set(id, old);
      continue;
    }
    same = false;
    const rest = state === "idle" || state === "running";
    const ends = old ? state === "done" || GONE.includes(state) || (rest && old.worked) : state === "done" || state === "idle";
    next.set(id, {
      state,
      worked: state === "working" || (!ends && !!old?.worked),
      ended: ends ? at : old?.ended,
      silent: (old?.silent ?? true) && (state === "running" || state === "away" || GONE.includes(state)),
    });
  }
  return same ? was : next;
}
/** Whether a session with this `run` came to rest after `at`, and does nothing now. */
export function restsSince(run: Run | undefined, at: number): boolean {
  if (!run) return false;
  return GONE.includes(run.state) || (["done", "idle", "running"].includes(run.state) && (run.ended ?? 0) > at);
}
const newestIn = (t: Thread): number => t.comments.reduce((n, c) => Math.max(n, c.at), t.at);

/** The counts of a session's threads: those where it is the person's turn first, then the newest comment's. */
export function entryOf(session: string, name: string, listed: boolean, threads: readonly Thread[], rests: Rests = never): Entry {
  const turn = (t: Thread) => Number(!!turnIn({ listed, rests }, t));
  const sorted = [...threads].sort((a, b) => turn(b) - turn(a) || newestIn(b) - newestIn(a));
  return {
    session,
    name,
    listed,
    open: sorted.filter((t) => t.state === "open").length,
    toSend: sorted.reduce((n, t) => n + toSendIn(t), 0),
    newest: sorted.reduce((n, t) => Math.max(n, newestIn(t)), 0),
    threads: sorted,
    rests,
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

const turnsIn = (e: Entry): number => e.threads.filter((t) => turnIn(e, t)).length;
/** A session's head in the list, beside what it has to send. "": nobody but its agent wrote, and nothing is asked of you. */
export function headOf(e: Entry): string {
  const n = turnsIn(e);
  if (n) return `your turn on ${n}`;
  if (e.toSend) return "";
  const all = e.threads.flatMap((t) => t.comments);
  return all.some(unsent) ? "none to send" : all.some((c) => c.by.kind !== "agent") ? "all sent" : "";
}
/** A button's number: what waits to be sent, else the threads where it is the person's turn, else what is open. One this window can neither send nor answer counts as open only. */
export function badge(all: readonly Entry[]): { n: number; what: "send" | "turn" | "open" } {
  const sum = (of: (e: Entry) => number) => all.reduce((n, e) => n + of(e), 0);
  const send = sum((e) => (e.listed ? e.toSend : 0));
  if (send) return { n: send, what: "send" };
  const turn = sum(turnsIn);
  return turn ? { n: turn, what: "turn" } : { n: sum((e) => e.open), what: "open" };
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

const spot = ({ place: p }: Thread): [string, number] =>
  "picture" in p ? [p.file ?? p.label ?? "", p.picture.n ?? 0] : "file" in p ? [String(p.file), p.lines?.[0] ?? 0] : ["", 0];
/** The open thread after `last`, the session's own order: by file, then by line or a picture's number; after the last one, the first. */
export function nextOpen(all: readonly Entry[], last?: string): { session: string; thread: string } | null {
  const line = inOrder(all).flatMap((e) =>
    e.threads
      .filter((t) => t.state === "open")
      .sort((a, b) => spot(a)[0].localeCompare(spot(b)[0]) || spot(a)[1] - spot(b)[1])
      .map((t) => ({ session: e.session, thread: t.id })),
  );
  return line[(line.findIndex((x) => x.thread === last) + 1) % line.length] ?? null;
}

/** What stands at a comment's lines now: the lines, or what to say in their place. */
export type Now = { lines: [number, number]; text: string } | { says: string };
/** A kept line, cut or whole (`places.ts` ends a cut one in `…`), against the one that stands there. */
const stands = (kept: string | undefined, line: string) => kept === line || (!!kept?.endsWith("…") && line.startsWith(kept.slice(0, -1)));
/**
 * The lines of `text` at `at`, where `findPlace` found `place` in it: 12 lines and 2,000 characters at most. It says
 * what stands there and judges nothing: an answer may be about another file. A long quote was kept cut (40 lines,
 * 2,000 characters): what is past it was not compared, and it says so.
 */
export function nowOf(place: { quote?: string; after?: string }, at: { lines: [number, number]; as: "same" | "moved" | "changed" } | null, text: string): Now {
  if (!at) return { says: "These lines cannot be found now." };
  const lines = text.split(/\r\n|\n|\r/).slice(at.lines[0] - 1, at.lines[1]);
  if (at.as === "same") {
    if (place.quote === lines.join("\n")) return { says: "These lines are as they were." };
    const kept = (place.quote ?? "").split("\n");
    const n = kept.length - (kept[kept.length - 1].replace(/…$/, "") === lines[kept.length - 1] ? 0 : 1);
    return { says: `${n > 1 ? `The first ${n} lines are as they were` : `The start is as it was`}. The rest was not compared.` };
  }
  // Nothing between its neighbours: `findPlace` gives the line that came after.
  if (at.as === "changed" && lines.length === 1 && stands(place.after?.split("\n")[0], lines[0])) return { says: "These lines are not there any more." };
  const shown = lines.slice(0, 12).join("\n").slice(0, 2000);
  return { lines: at.lines, text: shown.length < lines.join("\n").length ? `${shown}…` : shown };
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
const spotKey = (p: Place): unknown =>
  "picture" in p ? [p.picture.id, p.picture.x, p.picture.y] : "file" in p ? [p.file, p.side ?? "new", ...(p.lines ?? []), p.label ?? ""] : "at" in p ? [p.view, p.at] : [];

/**
 * One of the four colours of a session or an extension, picked from its id (ASCII) as the host picks it for the views
 * (`face` in `threads.rs`): FNV-1a's remainder by four, of which its last two bits are all that counts.
 */
export const toneOf = (id: string): 1 | 2 | 3 | 4 => (1 + [...id].reduce((h, c) => ((h ^ c.charCodeAt(0)) * 3) & 3, 1)) as 1 | 2 | 3 | 4;

export const plural = (n: number, one: string): string => `${n} ${one}${n === 1 ? "" : "s"}`;
/** The bottom line once a session's agent wrote: `answered` threads, and `begun` ones of its own. */
export const answeredLine = (who: string, answered: number, begun: number): string =>
  `${who} ${[answered && `answered ${plural(answered, "comment")}`, begun && `wrote ${answered ? begun : plural(begun, "comment")}`].filter(Boolean).join(" and ")}`;
/** The Send question's title: how many of how many. */
export const sendTitle = (name: string, taken: number, left: number): string => `Send ${left ? `${taken} of ${taken + left} comments` : plural(taken, "comment")} to ${name}?`;
export const sameIds = (a: readonly string[], b: readonly string[]): boolean => a.length === b.length && a.every((x, i) => x === b[i]);
