// Where each file was left in the File tab's Editor (its scroll and its selections, a Markdown preview's scroll), so a file shown again opens
// there, as the old ADE kept Monaco's view state per file. Memory only: the app closing forgets it.

export type Pos = { line: number; column: number };
export type Sel = { anchor: Pos; head: Pos };
export interface ViewState {
  /** The Editor's `scrollOffset()`, in points. */
  scroll?: { x: number; y: number };
  /** The Editor's `selections()`, the primary last. */
  selections?: Sel[];
  /** A Markdown file's preview: how far down it was scrolled, in points (`Preview` in `aside.tsx`). */
  preview?: number;
}

/** How many files are remembered: past it, the one stored longest ago goes. */
export const VIEW_MAX = 200;

/** Keep `s` for `path` as the newest; over `max` files, the oldest are dropped. */
export function remember(m: Map<string, ViewState>, path: string, s: ViewState, max = VIEW_MAX): void {
  m.delete(path);
  m.set(path, s);
  for (const k of m.keys()) {
    if (m.size <= max) break;
    m.delete(k);
  }
}

/** `sel` fitted to `text` (`\n` line ends) as it is now: a line past its end goes to the last, a column to its line's end. */
export function fitted(sel: Sel[], text: string): Sel[] {
  const lines = text.split("\n");
  const fit = (p: Pos): Pos => {
    const line = Math.max(0, Math.min(p.line, lines.length - 1));
    return { line, column: Math.max(0, Math.min(p.column, lines[line].length)) };
  };
  return sel.map((s) => ({ anchor: fit(s.anchor), head: fit(s.head) }));
}
