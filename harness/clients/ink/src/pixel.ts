/**
 * The design's pixel mark, drawn in a terminal — port of the ratatui
 * client's `widgets/pixel.rs`, over the same generated frames
 * (`@orrery/cells`' `pixelFrames`).
 *
 * The banner's mark is two pixels to a cell: `▀` in the top pixel's colour on
 * the bottom pixel's, `▄` when only the bottom one is lit; a 13 px sprite with
 * its motion margin is 15 columns by 8 rows. The inline mark is two cells of
 * one row: the frame pooled to 4 × 4 braille dots, a dot lit when at least
 * 30 % of its pixels are, each cell in the colour its lit pixels are most of,
 * weighted by brightness. Both animate on the clock: frame `ms·fps/1000 mod n`.
 */

import { pixelFrames } from "@orrery/cells";

/** One painted cell: a glyph and its colours (`0xRRGGBB`). */
export interface PixelCell {
  ch: string;
  fg?: number;
  bg?: number;
}

/** A state's animation; `light` picks the design's frames for paper. */
function anim(state: string, light = false): pixelFrames.Anim {
  const states = light ? pixelFrames.LIGHT_STATES : pixelFrames.STATES;
  return states.find((a) => a.name === state) ?? (light ? pixelFrames.LIGHT_IDLE : pixelFrames.IDLE);
}

/** The frame of an animation `ms` into it, looping. */
export function frameAt(a: pixelFrames.Anim, ms: number): readonly string[] {
  const n = Math.max(a.frames.length, 1);
  return a.frames[Math.floor((ms * a.fps) / 1000) % n] ?? [];
}

function colour(rows: readonly string[], palette: readonly number[], x: number, y: number): number | null {
  const k = rows[y]?.[x];
  if (k === undefined || k === ".") return null;
  return palette[k.charCodeAt(0) - 97] ?? null;
}

/** Terminal row `r` of the banner's mark in `state`, `w` cells wide. */
export function markRow(state: string, ms: number, r: number, w: number, light = false): PixelCell[] {
  const a = anim(state, light);
  const rows = frameAt(a, ms);
  const out: PixelCell[] = [];
  const width = rows[0]?.length ?? 0;
  for (let x = 0; x < w; x += 1) {
    const top = x < width ? colour(rows, a.palette, x, r * 2) : null;
    const bot = x < width ? colour(rows, a.palette, x, r * 2 + 1) : null;
    if (top !== null) out.push(bot !== null ? { ch: "▀", fg: top, bg: bot } : { ch: "▀", fg: top });
    else if (bot !== null) out.push({ ch: "▄", fg: bot });
    else out.push({ ch: " " });
  }
  return out;
}

/** How bright a colour reads, `0..=2550`. */
function luma(c: number): number {
  return ((c >> 16) & 0xff) * 3 + ((c >> 8) & 0xff) * 6 + (c & 0xff);
}

/** The braille bit of each pixel in a cell, by `[row][column]`. */
const BRAILLE = [
  [0x01, 0x08],
  [0x02, 0x10],
  [0x04, 0x20],
  [0x40, 0x80],
];

/** The inline mark: two cells, the frame pooled to 4 × 4 braille dots. */
export function markTiny(state: string, ms: number, light = false): PixelCell[] {
  const DOTS = 4;
  const a = anim(state, light);
  const rows = frameAt(a, ms);
  const n = pixelFrames.SIZE;
  const span = (d: number): [number, number] => [1 + Math.floor((d * n) / DOTS), 1 + Math.floor(((d + 1) * n) / DOTS)];
  const out: PixelCell[] = [];
  for (let cx = 0; cx < 2; cx += 1) {
    let bits = 0;
    const weights: [number, number][] = [];
    for (let dy = 0; dy < DOTS; dy += 1) {
      for (let ddx = 0; ddx < 2; ddx += 1) {
        const dx = cx * 2 + ddx;
        const [x0, x1] = span(dx);
        const [y0, y1] = span(dy);
        let lit = 0;
        let all = 0;
        for (let y = y0; y < y1; y += 1) {
          for (let x = x0; x < x1; x += 1) {
            all += 1;
            const c = colour(rows, a.palette, x, y);
            if (c === null) continue;
            lit += 1;
            const w = luma(c) * luma(c) + 1;
            const hit = weights.find((p) => p[0] === c);
            if (hit) hit[1] += w;
            else weights.push([c, w]);
          }
        }
        if (lit * 10 >= all * 3) bits |= BRAILLE[dy]![ddx]!;
      }
    }
    // Rust's `max_by_key` keeps the last of equals.
    let best: [number, number] | null = null;
    for (const p of weights) {
      if (best === null || p[1] > best[1] || (p[1] === best[1] && luma(p[0]) >= luma(best[0]))) best = p;
    }
    if (best === null || bits === 0) out.push({ ch: " " });
    else out.push({ ch: String.fromCodePoint(0x2800 + bits), fg: best[0] });
  }
  return out;
}
