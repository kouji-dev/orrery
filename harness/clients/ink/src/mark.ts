/**
 * The mark (decision 0043, plan 38): the banner's logo and the status line's
 * two-cell glyph, drawn through `@getorrery/anim` from the definition the host
 * sent (`store.state().anims`). Nothing here knows what the mark looks like.
 *
 * What the terminal showed us at startup decides how (`setGraphics`, once):
 *
 * - **image** — Kitty, iTerm2 or Sixel: Ink reserves the box as blank cells and
 *   `ImageLayer` writes the picture over it after every paint (fullscreen.tsx):
 *   fine pixel frames in the banner (`pixelFine`, else `pixel`), the vector's whole
 *   box in the status line's two cells;
 * - **pixel** — truecolor without images: the definition's sprite, `▀` cells,
 *   and the state's glyph in the status line's two cells (decision 0121);
 * - **glyphs** — mono or no truecolor: the definition's glyph.
 *
 * Without the definition (a host that did not send one) the box stays blank.
 */

import { type Line, hfit } from "@getorrery/cells";
import { type Box, type Cell, type Mode, type Protocol, choose, glyphAt, pixelCells } from "@getorrery/anim";
import type { AnimDef } from "@getorrery/protocol";

import type { ThemeKind } from "./paint.js";

/** What the terminal can show, from the startup probe. */
export interface Graphics {
  protocol: Protocol | null;
  /** Cell size in pixels. */
  cell: { w: number; h: number };
}

let graphics: Graphics = { protocol: null, cell: { w: 8, h: 16 } };

/** Set once at startup, before the first paint. */
export function setGraphics(g: Graphics): void {
  graphics = g;
}

export function getGraphics(): Graphics {
  return graphics;
}

let reduced = false;

/** Reduced motion (`[ui] motion`, `ORRERY_REDUCED_MOTION`): every mark holds its settled frame. Set once at startup. */
export function setReduced(on: boolean): void {
  reduced = on;
}

/** Whether marks, spinners and blinking hold still. */
export function isReduced(): boolean {
  return reduced;
}

/** The time a mark is drawn at: `now`, or under reduced motion a loop's first frame and a one-shot's (`done`, `error`) last. */
export function shownAt(def: AnimDef, state: string, now: number, still = reduced): number {
  if (!still) return now;
  // An hour is past the end of any one-shot, which then holds its last frame.
  return def.states[state]?.loop === false ? 3_600_000 : 0;
}

/** The definitions the host sent, by id. */
export type Anims = Readonly<Record<string, AnimDef>> | undefined;

/** A row marker the screen puts where the banner's logo goes: `pixel:<anim>:<state>:<row>:<rows>`. */
export const PIXEL = "pixel:";

/** The marker's parts, or `null` when `cls` is not one. */
export function parseMarker(cls: string): { anim: string; state: string; row: number; rows: number } | null {
  if (!cls.startsWith(PIXEL)) return null;
  const [, anim = "orrery", state = "idle", row = "0", rows = "1"] = cls.split(":");
  return { anim, state, row: Number(row), rows: Number(rows) };
}

/** The definition's theme name for a palette. */
export function themeName(kind: ThemeKind): string {
  return kind === "paper" ? "paper" : "graphite";
}

/** How the mark is drawn in this palette on this terminal. */
export function modeFor(kind: ThemeKind): Mode {
  return choose(graphics.protocol, kind === "graphite" || kind === "paper", kind === "mono");
}

/** The cells of a box a drawing fills, as wide as the element's run is. */
export function boxWidth(def: AnimDef | undefined, run: number): number {
  return Math.min(run, def?.pixel?.size ?? run);
}

let memo: { key: string; rows: Cell[][] } | null = null;

/**
 * Row `row` of a `w` x `h` box showing `state` of `anim` at `now`. Image mode
 * is blank (the layer draws over it); pixel mode is the sprite; glyph mode is
 * the glyph in the box's middle.
 */
export function markCells(anims: Anims, kind: ThemeKind, anim: string, state: string, now: number, row: number, w: number, h: number): Cell[] {
  const blank = (): Cell[] => Array.from({ length: w }, () => ({ ch: " " }));
  const def = anims?.[anim];
  if (!def) return blank();
  const at = shownAt(def, state, now);
  const m = modeFor(kind);
  if (m.mode === "image") return blank();
  // Two cells cannot hold the logo; a definition with no glyphs keeps its braille.
  const dot = h === 1 && w === 2 && Object.keys(def.glyphs ?? {}).length > 0;
  if (m.mode === "glyphs" || dot) {
    const out = blank();
    if (row === Math.floor((h - 1) / 2)) out[Math.floor((w - 1) / 2)] = { ch: glyphAt(def, state, at) || " " };
    return out;
  }
  const key = `${anim}|${themeName(kind)}|${state}|${at}|${w}x${h}`;
  if (memo?.key !== key) memo = { key, rows: pixelCells(def, themeName(kind), state, at, w, h) };
  return memo.rows[row] ?? blank();
}

/**
 * Where the mark's image boxes are in these rows (what the `ImageLayer` draws
 * over): the banner's marker runs, stacked, when all of the block's rows are
 * on screen; and the status' two-cell `px` run. A banner block cut by the
 * viewport is not a box.
 */
export function findBoxes(rows: readonly Line[], width: number, anims: Anims, kind: ThemeKind): Box[] {
  const out: Box[] = [];
  const open: { box: Box; next: number; rows: number }[] = [];
  const theme = themeName(kind);
  rows.forEach((line, row) => {
    let col = 0;
    let cut = line;
    const head = line[0];
    if (head?.k === "t" && head.cls === "preview") cut = line.slice(1);
    for (const s of hfit(cut, width)) {
      let w: number;
      if (s.k === "t") w = Array.from(s.text).length;
      else if (s.k === "px") w = 2;
      else if (s.k === "spin") w = 1;
      else w = s.w;
      const marker = s.k === "t" ? parseMarker(s.cls) : null;
      if (marker) {
        const def = anims?.[marker.anim];
        const bw = boxWidth(def, w);
        const at = open.find((o) => o.box.col === col && o.next === marker.row);
        if (def && marker.row === 0) {
          const box: Box = { def, theme, state: marker.state, col, row, w: bw, h: 1 };
          open.push({ box, next: 1, rows: marker.rows });
        } else if (at) {
          at.box.h += 1;
          at.next += 1;
        }
      } else if (s.k === "px") {
        const def = anims?.[s.anim];
        if (def) out.push({ def, theme, state: s.state, col, row, w: 2, h: 1 });
      }
      col += w;
    }
  });
  for (const o of open) if (o.next === o.rows) out.push(o.box);
  return out.sort((a, b) => a.row - b.row || a.col - b.col);
}
