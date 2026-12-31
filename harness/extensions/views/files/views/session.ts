// What the File tab knows of the files it holds, apart from drawing: which are open as tabs and which is shown,
// back and forward through what was shown, the recent files, the breadcrumb and the caret's place.

import { baseName, relative, type Doc } from "./files";

export interface Session {
  /** The tabs, in order. */
  open: string[];
  active?: string;
  /** What was shown before, the last one last. */
  back: string[];
  forward: string[];
  /** The files shown, the last one first. */
  recent: string[];
}

export const EMPTY: Session = { open: [], back: [], forward: [], recent: [] };
export const RECENT_MAX = 20;
/** A text over this many characters opens read only: nsh's Editor keeps every line it is given. */
export const LARGE = 2 * 1024 * 1024;
/** Opens read only for its size. Not one whose unsaved text came back: it grew past `LARGE` while it was edited. */
export const isLarge = (d: Doc | undefined) => d?.ok === true && (!!d.big || (!d.edited && d.text.length > LARGE));
/** Whether a save may write it: not an image, not large (`isLarge`), and UTF-8 (a save would re-encode it). */
export const editable = (d: Doc | undefined) => d?.ok === true && !d.image && !d.lossy && !isLarge(d);

const without = (list: readonly string[], path: string) => list.filter((p) => p !== path);

/** `path` shown: a tab of its own after the shown one when it had none, the one shown before kept for back. */
function show(s: Session, path: string): Session {
  const at = s.open.indexOf(s.active ?? "");
  const open = s.open.includes(path) ? s.open : at < 0 ? [...s.open, path] : [...s.open.slice(0, at + 1), path, ...s.open.slice(at + 1)];
  return { ...s, open, active: path, recent: [path, ...without(s.recent, path)].slice(0, RECENT_MAX) };
}

/** Open `path`, or show its tab. */
export function openIn(s: Session, path: string): Session {
  if (s.active === path) return show(s, path);
  return { ...show(s, path), back: s.active ? [...s.back, s.active] : s.back, forward: [] };
}

/** Close `path`'s tab; the tab to its right is shown, else the one to its left. */
export function closeIn(s: Session, path: string): Session {
  const i = s.open.indexOf(path);
  if (i < 0) return s;
  const open = without(s.open, path);
  const active = s.active === path ? (open[i] ?? open[i - 1]) : s.active;
  return { ...s, open, active, back: without(s.back, path), forward: without(s.forward, path) };
}

/** Close every tab but `keep`'s. */
export function closeOthersIn(s: Session, keep: string): Session {
  if (!s.open.includes(keep)) return s;
  return { ...s, open: [keep], active: keep, back: [], forward: [] };
}

/** Show what was shown before (reopened when its tab was closed); nothing to go back to: the same session. */
export function goBack(s: Session): Session {
  const to = s.back.at(-1);
  if (!to) return s;
  return { ...show(s, to), back: s.back.slice(0, -1), forward: s.active ? [s.active, ...s.forward] : s.forward };
}

export function goForward(s: Session): Session {
  const [to, ...rest] = s.forward;
  if (!to) return s;
  return { ...show(s, to), forward: rest, back: s.active ? [...s.back, s.active] : s.back };
}

/** The tab `by` places from the shown one, around the ends. */
export function cycle(s: Session, by: 1 | -1): Session {
  if (s.open.length < 2 || !s.active) return s;
  const i = s.open.indexOf(s.active);
  return openIn(s, s.open[(i + by + s.open.length) % s.open.length]);
}

/** The folder's name, then each folder down to the file: `shop › src › a.ts`. */
export function crumbs(root: string, path: string): string[] {
  const rel = relative(root, path);
  const parts = rel.split(/[\\/]/).filter(Boolean);
  return rel === path ? parts : [baseName(root.replace(/[\\/]+$/, "")), ...parts];
}

/** Tab titles: the file's name, with its folder when another open file has the same name. */
export function titles(open: readonly string[]): Map<string, string> {
  const out = new Map<string, string>();
  for (const p of open) {
    const n = baseName(p);
    const twin = open.some((q) => q !== p && baseName(q) === n);
    const dir = p.slice(0, p.length - n.length - 1);
    out.set(p, twin ? `${n} · ${baseName(dir)}` : n);
  }
  return out;
}

/** Where the caret is, as people count: `Ln 12, Col 4`. */
export function caretText(at: { line: number; column: number } | undefined): string {
  return at ? `Ln ${at.line + 1}, Col ${at.column + 1}` : "";
}

/** The open files with unsaved edits, in tab order. */
export const dirtyOf = (open: readonly string[], dirty: (path: string) => boolean) => open.filter(dirty);
