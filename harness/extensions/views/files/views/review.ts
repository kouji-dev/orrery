// A comment on a file, apart from drawing (`comment.tsx` draws it): which lines a drag or a selection names, the
// quote a preview selection gives, the text Review is sent, and where the Editor's marks go.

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
