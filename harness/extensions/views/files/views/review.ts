// A comment on a file, apart from drawing (`comment.tsx` draws it): which lines a drag or a selection names, the
// quote a preview selection gives, the text Review is sent, and where the Editor's marks go.

import { agents, exec, focused, notify, run, type Found, type Mark as Thread, type Result } from "@getorrery/app";
// By namespace: an app before decision 0217 has no `threads`, and naming it would stop Files from loading there.
import * as app from "@getorrery/app";
import { baseName, lf, parentOf, relative, sessionAt } from "./files";
import { whereOf } from "./markdown";

/** Lines `a` to `b` (from 1), either way round: a drag up names the same lines as a drag down. */
export const span = (a: number, b: number) => ({ start: Math.min(a, b), end: Math.max(a, b) });

/** The lines of the blocks a selection is in (each from 1); none: `undefined`. */
export function spanOf(blocks: readonly { start: number; end: number }[]): { start: number; end: number } | undefined {
  if (!blocks.length) return undefined;
  return { start: Math.min(...blocks.map((b) => b.start)), end: Math.max(...blocks.map((b) => b.end)) };
}

/** The most of a selection a comment quotes, as the old ADE did: a pointer for the agent, not a transcript. */
export const QUOTE_MAX = 160;

/** What is selected, as one line of at most `QUOTE_MAX` characters (`…` at the end of a longer one). */
export function quoteOf(selected: string): string {
  const one = selected.replace(/\s+/g, " ").trim();
  return one.length > QUOTE_MAX ? `${one.slice(0, QUOTE_MAX - 1)}…` : one;
}

/** The text Review is sent: the quote first, as a `> ` line, then the note. */
export const withQuote = (note: string, quote?: string) => (quote ? `> ${quote}\n${note.trim()}` : note.trim());

/** A line as the Editor shows it: its first row's top and the height of its rows, in the root view's points. */
export interface LineBox {
  /** From 1. */
  line: number;
  top: number;
  height: number;
}

/** The line at `y` (the root view's points): the last whose top is at or above it; above or below them all, none. */
export function lineAtY(boxes: readonly LineBox[], y: number): number | undefined {
  let at: LineBox | undefined;
  for (const b of boxes) if (b.top <= y) at = b;
  return at && y < at.top + at.height ? at.line : undefined;
}

/** The Editor's range (lines and columns from 0) that marks lines `start` to `end` (from 1) of `text`, end not included. */
export function markRange(start: number, end: number, text: string) {
  const lines = text.split("\n");
  const last = Math.min(end, lines.length);
  // Ending at the next line's start leaves that line out; the last line ends at its own end.
  const to = last < lines.length ? { line: last, column: 0 } : { line: last - 1, column: lines[last - 1].length };
  return { start: { line: Math.max(0, Math.min(start, last) - 1), column: 0 }, end: to };
}

/** The lines an Editor selection covers (from 1): its anchor's and its head's, either way round. */
export const selectedLines = (s: { anchor: { line: number }; head: { line: number } }) => span(s.anchor.line + 1, s.head.line + 1);

/** The app's comments, where the app keeps them. */
export const threads = (app as { threads?: typeof app.threads }).threads;
/** A comment asked for: the file, its lines (from 1), and what the preview's selection quotes. */
export interface Ask {
  path: string;
  root: string;
  start: number;
  end: number;
  quote?: string;
}

/** A failed call said as one line: the refusal's why and fix, or the error. */
export const failText = (r: Result<unknown>) => (r.ok ? "" : "refused" in r ? `${r.refused.why}: ${r.refused.fix}` : r.error);

/** The session a comment on `a` goes to: the one in front when it is of that folder, stopped or not, else one running there. */
export const session = (a: { root: string; path: string }) => sessionAt(a.root, a.path, agents(), focused());

/** The file's path from the session's folder, with `/`. */
const inFolder = (a: { root: string; path: string }) => relative(a.root, a.path).replace(/\\/g, "/");

/** The file's path as a thread names it, and as Review and Changes do: from the repository's top; in no repository, from the session's folder. */
export async function threadFile(a: { root: string; path: string }): Promise<string> {
  const r = await exec("git", ["rev-parse", "--show-prefix"], { cwd: parentOf(a.path) });
  return r.ok && r.value.code === 0 ? r.value.stdout.replace(/\r?\n$/, "") + baseName(a.path) : inFolder(a);
}

/** Open the app's box on `a`, a file that holds `text`, at the press, for the session `id`. */
export async function write(t: NonNullable<typeof threads>, a: Ask, text: string, id: string, at?: { x: number; y: number }) {
  const r = await t.write(t.place(await threadFile(a), lf(text), [a.start, a.end]), at, id);
  if (!r.ok) notify(`The comment box did not open. ${failText(r)}`);
}

/** An open thread and the lines (from 1) it stands at now. */
export interface Spot {
  of: Thread;
  at: Found;
}
/** The threads of the session in the file's folder. */
export const threadsAt = (a: { root: string; path: string }): Thread[] => {
  const id = threads && session(a);
  return threads && id ? threads.of(id) : [];
};
/** The open ones of `all` on `file` (`threadFile`) as it is now: one on a deleted line is in Changes. */
export const openOn = (all: Thread[], file: string): Thread[] => all.filter((m) => m.state === "open" && "file" in m.place && m.place.file === file && m.place.side !== "old");
/** Those, where they stand in `text`: read only when there is one. */
export function spotsIn(all: Thread[], file: string, text: () => string): Spot[] {
  const t = threads;
  const mine = openOn(all, file);
  if (!t || !mine.length) return [];
  const now = lf(text());
  return mine.flatMap((of) => {
    const at = t.find(of.place, now);
    return at ? [{ of, at }] : [];
  });
}

/** Put `note` on `a` into Review's queue, in an app with no threads. What failed, and what to do, is said. */
export async function queueInReview(a: Ask, note: string): Promise<"added" | "failed" | "no session"> {
  const id = session(a);
  if (!id) {
    notify(`No session runs in ${a.root} any more: start one there and comment again.`);
    return "no session";
  }
  const r = await run("review.comment", [id, inFolder(a), whereOf(a), withQuote(note, a.quote)]);
  notify(r.ok ? "Added to Review" : `Not added to Review. ${failText(r)}`);
  return r.ok ? "added" : "failed";
}
