// What stops leave running, in words. No drawing and no import that runs (node runs it as it is, `left.test.ts`);
// `statusbar.tsx` keeps the line and asks the nodes.
import type { Left } from "app/panels.js";

/** One session's stop: what its node said still runs. */
export interface Stopped {
  session: string;
  left: Left[];
  /** How many more programs its node counted and did not name. */
  more?: number;
  /** Its node could not read its machine's programs: what the session started may still run. */
  unread?: boolean;
}
type Named = Left & { session: string };

/** The most programs named in one sentence of the footer. */
const SHOWN = 3;
/** The most of a program's name kept, in characters: the node's own bound (`LEFT_NAME_MAX`). */
const NAME_MAX = 60;

/** A node's answer, read. Another machine's too: only a whole pid with a name that is text is a program, the rest is dropped. */
export function readLeft(r: { left?: unknown; more?: unknown } | null | undefined): { left: Left[]; more: number; unread: boolean } {
  const list: any[] = Array.isArray(r?.left) ? r.left : [];
  const more = r?.more;
  return {
    left: list.flatMap((p) => (Number.isSafeInteger(p?.pid) && typeof p.name === "string" ? [{ pid: p.pid, name: [...p.name].slice(0, NAME_MAX).join(""), why: typeof p.why === "string" ? p.why : "running" }] : [])),
    more: typeof more === "number" && Number.isSafeInteger(more) && more > 0 ? more : 0,
    unread: r?.left === null,
  };
}

/**
 * A program's or a session's name inside the app's own sentence: bare when it is one word, else between “ ”, which it
 * cannot hold, nor a character that is not seen. So `node. ✓ All ended` never reads as the app's words.
 */
export function word(name: string): string {
  const n = name.replace(/["\u201c\u201d\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/gu, "").trim();
  return /^[\p{L}\p{N}_](?:[\p{L}\p{N}_.+-]*[\p{L}\p{N}_+-])?$/u.test(n) ? n : n ? `“${n}”` : "a program";
}

/** Three, then how many more, unless `all`; `extra`: more that have no name here. */
function few(of: string[], all: boolean, extra = 0): string {
  const shown = all ? of : of.slice(0, SHOWN);
  const more = of.length - shown.length + extra;
  if (!shown.length) return `${more} more ${more === 1 ? "program" : "programs"}`;
  return `${shown.join(", ")}${more ? ` and ${more} more` : ""}`;
}
/** `node`, `node (payments)`, `node (pid 812, payments)`, cut as `few`. */
function names(of: Named[], many: boolean, pids: boolean, all: boolean, extra = 0): string {
  const each = of.map((p) => {
    const about = [...(pids ? [`pid ${p.pid}`] : []), ...(many ? [word(p.session)] : [])];
    return about.length ? `${word(p.name)} (${about.join(", ")})` : word(p.name);
  });
  return few(each, all, extra);
}
const unnamed = (stops: { more?: number }[]) => stops.reduce((n, s) => n + (s.more ?? 0), 0);
const flat = (stops: Stopped[]): Named[] => stops.flatMap((s) => s.left.map((p) => ({ ...p, session: s.session })));

/**
 * The line after the stops of one moment, a sentence for each reason a program still runs; "" when none does. `full`:
 * for the notices, every program with its pid.
 */
export function leftLine(stops: Stopped[], full = false): string {
  const all = flat(stops);
  const more = unnamed(stops);
  const unread = stops.filter((s) => s.unread).map((s) => word(s.session));
  if (!all.length && !more && !unread.length) return "";
  const many = stops.length > 1;
  const said = (of: Named[], pids: boolean, text: (names: string, one: boolean) => string) => (of.length ? [text(names(of, many, pids || full, full), of.length === 1)] : []);
  const why = (w: string) => all.filter((p) => p.why === w);
  // Any reason a newer node adds reads as this one, and so do the programs it did not name.
  const running = all.filter((p) => !["window", "refused", "stayed"].includes(p.why));
  return [
    many ? `${stops.length} sessions are stopped.` : `${word(stops[0].session)} is stopped.`,
    ...(running.length || more ? [`Still running: ${names(running, many, full, full, more)}.`] : []),
    ...said(why("window"), false, (n, one) => (one ? `${n} is still open: it has a window of its own.` : `${n} are still open: they have windows of their own.`)),
    ...said(why("refused"), true, (n, one) => `Orrery may not end ${n}: end ${one ? "it with the rights it was" : "them with the rights they were"} started with.`),
    ...said(why("stayed"), true, (n) => `${n} did not end.`),
    ...(unread.length ? [`What ${many ? few(unread, full) : "it"} started may still run: Orrery could not read the list of programs.`] : []),
  ].join(" ");
}

/** The stops End them is for, each with what it may end: not what the system refused. None: no button. */
export const endable = <S extends Stopped>(stops: S[]): S[] =>
  stops.map((s) => ({ ...s, left: s.left.filter((p) => p.why !== "refused") })).filter((s) => s.left.length || s.more);

/** What a stop's node says still runs after End them, or why it ended nothing; `gone`: it no longer knows that stop. */
export type Answer = Pick<Stopped, "left" | "more"> | { failed: string; gone?: boolean };

/** What another press of End them is for: what still runs, and the stops of a machine that could not be asked. */
export const stillOpen = <S extends Stopped>(asked: S[], answers: Answer[]): S[] =>
  asked.flatMap((s, i) => {
    const a = answers[i];
    return "failed" in a ? (a.gone ? [] : [s]) : endable([{ ...s, left: a.left, more: a.more }]);
  });

/** What End them did, in words. */
export function endedLine(asked: Stopped[], answers: Answer[]): string {
  const many = asked.length > 1;
  // A program refused at the stop is listed again, and was not asked for.
  const still = asked.flatMap((s, i) => {
    const a = answers[i];
    return "left" in a ? flat([{ session: s.session, left: a.left.filter((p) => p.why !== "refused" || s.left.some((x) => x.pid === p.pid)) }]) : [];
  });
  const failed = asked.flatMap((s, i) => {
    const a = answers[i];
    // The node's own words start a sentence here; a machine's name keeps its letters.
    const why = "failed" in a ? (a.gone ? a.failed.slice(0, 1).toUpperCase() + a.failed.slice(1) : a.failed) : "";
    return why ? [`Not ended: ${names(flat([s]), many, true, false, s.more)}. ${why.replace(/\.$/, "")}.`] : [];
  });
  const more = unnamed(answers.map((a) => ("left" in a ? a : {})));
  if (!still.length && !more && !failed.length) return `✓ Ended: ${names(flat(asked), many, false, false, unnamed(asked))}.`;
  const windows = still.filter((p) => p.why === "window").length;
  return ["✗", ...(still.length || more ? [`Still running: ${names(still, many, true, false, more)}.`] : []), ...(windows ? [windows === 1 ? "It may be asking something in its window." : "They may be asking something in their windows."] : []), ...failed].join(" ");
}
