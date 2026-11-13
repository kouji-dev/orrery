/**
 * The prompt's caret: where typing goes in a multi-line input, and the keys
 * that move it and edit around it. Pure, so the fullscreen screen and the
 * inline composer share it, key for key with ratatui's `composer.rs`.
 *
 * Limits:
 * - Indices are UTF-16 units. A move never lands inside a surrogate pair, but a
 *   combining mark or a joined emoji takes several steps.
 * - A word is a run of non-whitespace, as in ratatui.
 * - Ctrl+K is the palette, so there is no kill to the end of the line.
 */

import { type Line, segWidth, sp, t as seg } from "@getorrery/cells";
import { useStdin } from "ink";
import { useEffect, useRef, type MutableRefObject } from "react";
import type { Key } from "./screen.js";

/** What is typed, and where typing goes. */
export interface Typed {
  text: string;
  at: number;
}

/** The keys this reads: the screen's `Key` fits it. */
export interface EditKey {
  code: string;
  ch?: string;
  ctrl?: boolean;
  alt?: boolean;
}

const space = (c: string | undefined): boolean => c !== undefined && /\s/.test(c);
const low = (c: number): boolean => c >= 0xdc00 && c <= 0xdfff;

/** One code point before `at`. */
export function prevAt(s: string, at: number): number {
  if (at <= 0) return 0;
  return at >= 2 && low(s.charCodeAt(at - 1)) ? at - 2 : at - 1;
}

/** One code point after `at`. */
export function nextAt(s: string, at: number): number {
  if (at >= s.length) return s.length;
  return at + 1 < s.length && low(s.charCodeAt(at + 1)) ? at + 2 : at + 1;
}

export function lineStart(s: string, at: number): number {
  return at === 0 ? 0 : s.lastIndexOf("\n", at - 1) + 1;
}

export function lineEnd(s: string, at: number): number {
  const i = s.indexOf("\n", at);
  return i < 0 ? s.length : i;
}

/** The start of the word before `at`: spaces, then the word. */
export function wordLeft(s: string, at: number): number {
  let i = at;
  while (i > 0 && space(s[i - 1])) i--;
  while (i > 0 && !space(s[i - 1])) i--;
  return i;
}

/** The end of the word after `at`: spaces, then the word. */
export function wordRight(s: string, at: number): number {
  let i = at;
  while (i < s.length && space(s[i])) i++;
  while (i < s.length && !space(s[i])) i++;
  return i;
}

export const onFirstLine = (t: Typed): boolean => !t.text.slice(0, t.at).includes("\n");
export const onLastLine = (t: Typed): boolean => !t.text.slice(t.at).includes("\n");

/** The caret one line up or down, at the same column or the line's end; null with no line there. */
export function vertical(t: Typed, up: boolean): number | null {
  const s = t.text;
  if (up ? onFirstLine(t) : onLastLine(t)) return null;
  const start = lineStart(s, t.at);
  const col = Array.from(s.slice(start, t.at)).length;
  const from = up ? lineStart(s, start - 1) : lineEnd(s, t.at) + 1;
  const to = lineEnd(s, from);
  let i = from;
  for (let n = 0; n < col && i < to; n++) i = nextAt(s, i);
  return i;
}

/** `put` typed at the caret. */
export function insert(t: Typed, put: string): Typed {
  return { text: t.text.slice(0, t.at) + put + t.text.slice(t.at), at: t.at + put.length };
}

const cut = (t: Typed, from: number, to: number): Typed => ({ text: t.text.slice(0, from) + t.text.slice(to), at: from });

/**
 * What an editing key does; null when `k` is not one (Enter, ↑↓, Esc, Tab are
 * the caller's). A ctrl or alt chord it does not know leaves `t` as it is: a
 * chord never types its letter.
 */
export function edit(t: Typed, k: EditKey): Typed | null {
  const { text: s, at } = t;
  if (k.code === "char" && k.ctrl) {
    if (k.ch === "a") return { text: s, at: lineStart(s, at) };
    if (k.ch === "e") return { text: s, at: lineEnd(s, at) };
    if (k.ch === "w") return cut(t, wordLeft(s, at), at);
    if (k.ch === "u") return { text: "", at: 0 };
    return t;
  }
  if (k.code === "char" && k.alt) {
    if (k.ch === "b") return { text: s, at: wordLeft(s, at) };
    if (k.ch === "f") return { text: s, at: wordRight(s, at) };
    return t;
  }
  switch (k.code) {
    case "char":
      return insert(t, k.ch ?? "");
    case "backspace":
      return cut(t, k.alt ? wordLeft(s, at) : prevAt(s, at), at);
    case "delete":
      return cut(t, at, nextAt(s, at));
    case "left":
      return { text: s, at: k.ctrl ? wordLeft(s, at) : prevAt(s, at) };
    case "right":
      return { text: s, at: k.ctrl ? wordRight(s, at) : nextAt(s, at) };
    case "home":
      return { text: s, at: lineStart(s, at) };
    case "end":
      return { text: s, at: lineEnd(s, at) };
    default:
      return null;
  }
}

const isCur = (s: Line[number]): boolean => s.k === "t" && s.cls === "cur";
const cps = (s: string): number => Array.from(s).length;

/** `l` with the cell at column `col` drawn as the caret too. */
function caretAt(l: Line, col: number): Line {
  const o: Line = [];
  let x = 0;
  for (const s of l) {
    const w = segWidth(s);
    if (s.k === "t" && col >= x && col < x + w) {
      const cs = Array.from(s.text);
      const i = col - x;
      if (i > 0) o.push(seg(cs.slice(0, i).join(""), s.cls));
      o.push(seg(cs[i]!, `${s.cls} cur`.trim()));
      if (i + 1 < cs.length) o.push(seg(cs.slice(i + 1).join(""), s.cls));
    } else o.push(s);
    x += w;
  }
  return o;
}

/**
 * The input's rows with the caret moved to `at` in `text`: the element draws it
 * after the text, this puts it on the cell where typing goes, on any line shown.
 * shortcut: a caret above the six lines the input shows stays after the text.
 */
export function placeCaret(rows: Line[], text: string, at: number): Line[] {
  if (at >= text.length) return rows;
  const r = rows.findIndex((l) => l.some(isCur));
  if (r < 0) return rows;
  const lines = text.split("\n");
  const before = text.slice(0, at).split("\n");
  const row = before.length - 1;
  const last = lines.length - 1;
  const target = r - (last - row);
  if (row < lines.length - 6 || target < 0) return rows;
  const cur = rows[r]!;
  const i = cur.findIndex(isCur);
  const end = cur.slice(0, i).reduce((n, s) => n + segWidth(s), 0);
  // Every row's text starts where the caret row's does; a long line shown by its end never puts the caret on the prefix.
  const start = end - (i > 0 ? segWidth(cur[i - 1]!) : 0);
  const col = Math.max(end - cps(lines[last]!) + cps(before[row]!), start);
  const o = rows.map((l, k) => (k === r ? l.map((s) => (isCur(s) ? sp(1) : s)) : l));
  o[target] = caretAt(o[target]!, col);
  return o;
}

/** Home or End, with ctrl, from a raw escape sequence; `null` for anything else. */
export function homeEnd(data: string): Key | null {
  const m = /^\u001B(?:\[(?:1;(\d))?([HF])|\[([1478])~|O([HF]))$/.exec(data);
  if (!m) return null;
  const letter = m[2] ?? m[4] ?? (m[3] === "1" || m[3] === "7" ? "H" : "F");
  const mods = m[1] !== undefined ? Number(m[1]) - 1 : 0;
  return { code: letter === "H" ? "home" : "end", ctrl: (mods & 4) !== 0, shift: (mods & 1) !== 0 };
}

/** Delete (`ESC [3~`), which Ink reports as `key.delete` just like Backspace's `DEL`. */
export const isDelete = (read: string): boolean => /^\u001B\[3(?:;\d+)?~$/.test(read);

/** The raw read behind the key `useInput` is handling, to tell Delete from Backspace. */
export function useLastRead(): MutableRefObject<string> {
  const last = useRef("");
  const { internal_eventEmitter: events } = useStdin();
  useEffect(() => {
    const on = (data: unknown): void => {
      last.current = String(data);
    };
    // Prepended: set before `useInput`'s handler reads the same read.
    events?.prependListener("input", on);
    return () => {
      events?.removeListener("input", on);
    };
  }, [events]);
  return last;
}
