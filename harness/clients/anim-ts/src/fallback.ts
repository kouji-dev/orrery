import type { AnimDef } from "@getorrery/protocol";

import { frameIndex } from "./player.js";
import type { Rgba } from "./raster.js";
import { stateOf, themeOf } from "./svg.js";

/** One painted cell: a glyph and its colours (`0xRRGGBB`). */
export interface Cell {
  ch: string;
  fg?: number;
  bg?: number;
}

const BLANK = (): Cell => ({ ch: " " });

/** The braille bit of each dot in a cell, by `[row][column]`. */
const BRAILLE = [
  [0x01, 0x08],
  [0x02, 0x10],
  [0x04, 0x20],
  [0x40, 0x80],
];

/** How bright a colour reads, `0..=2550`. */
const luma = (c: number): number => ((c >> 16) & 0xff) * 3 + ((c >> 8) & 0xff) * 6 + (c & 0xff);

/** The glyph the definition shows for `state` `ms` into it. Empty when it has none. */
export function glyphAt(def: AnimDef, state: string, ms: number): string {
  const all = def.glyphs ?? {};
  const g = all[state] ?? all["idle"] ?? Object.values(all)[0];
  if (!g || g.frames.length === 0) return "";
  return g.frames[Math.floor(ms / Math.max(g.ms, 1)) % g.frames.length]!;
}

function pixelState(def: AnimDef, theme: string, state: string) {
  const px = def.pixel;
  if (!px) return null;
  const set = px.themes[themeOf(def, theme).name] ?? Object.values(px.themes)[0];
  const st = set?.[stateOf(def, state)] ?? set?.["idle"] ?? Object.values(set ?? {})[0];
  return st && st.frames.length > 0 ? st : null;
}

/** The frames a large box's picture draws: `pixelFine` when it has the state, else `pixel`. */
function pictureState(def: AnimDef, theme: string, state: string) {
  const fine = def.pixelFine;
  const set = fine ? (fine.themes[themeOf(def, theme).name] ?? Object.values(fine.themes)[0]) : undefined;
  const st = set?.[stateOf(def, state)];
  return st && st.frames.length > 0 ? st : pixelState(def, theme, state);
}

/** As `pixelFrame`, of the frames a large box's picture draws. */
export function pictureFrame(def: AnimDef, theme: string, state: string, ms: number): number | null {
  const st = pictureState(def, theme, state);
  if (!st) return null;
  return frameIndex({ fps: st.fps, frames: st.frames.length, loop: def.states[stateOf(def, state)]?.loop ?? true }, ms);
}

/** Which pixel frame plays `ms` into `state`: they repeat, and a state whose `loop` is off holds its last. `null` without frames. */
export function pixelFrame(def: AnimDef, theme: string, state: string, ms: number): number | null {
  const st = pixelState(def, theme, state);
  if (!st) return null;
  return frameIndex({ fps: st.fps, frames: st.frames.length, loop: def.states[stateOf(def, state)]?.loop ?? true }, ms);
}

/**
 * Frame `frame` of what `pictureFrame` counts (`pixelFine`, else `pixel`) as a picture: scaled nearest-neighbour by a whole number to
 * the largest square in `w` x `h`, centred, so every pixel is the same size. A box
 * smaller than the sprite scales down, unevenly. `null` without frames.
 */
export function spriteImage(def: AnimDef, theme: string, state: string, frame: number, w: number, h: number): Rgba | null {
  const st = pictureState(def, theme, state);
  const rows = st?.frames[frame];
  if (!st || !rows) return null;
  const data = new Uint8Array(w * h * 4);
  const size = rows.length;
  const fit = Math.min(w, h);
  const side = fit >= size ? Math.floor(fit / size) * size : fit;
  const [ox, oy] = [Math.floor((w - side) / 2), Math.floor((h - side) / 2)];
  for (let y = 0; y < side; y += 1) {
    for (let x = 0; x < side; x += 1) {
      const k = rows[Math.floor((y * size) / side)]?.[Math.floor((x * size) / side)];
      const hex = k === undefined || k === "." ? undefined : st.palette[k.charCodeAt(0) - 97];
      if (hex === undefined) continue;
      const at = ((y + oy) * w + x + ox) * 4;
      const c = parseInt(hex.slice(1), 16);
      data.set([(c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff, 0xff], at);
    }
  }
  return { w, h, data };
}

/**
 * The pixel path: the definition's sprite for `state` at `ms`, drawn into a
 * `w` x `h` cell box.
 *
 * A box of one row pools the sprite into braille dots (a dot is lit when 30 %
 * of its pixels are, each cell takes the colour its lit pixels are most of,
 * weighted by brightness); the sprite's 1 px motion margin is left out. Any
 * taller box draws two pixels to a cell, `▀` in the top pixel's colour on the
 * bottom pixel's, `▄` when only the bottom one is lit; columns past the sprite
 * are blank.
 */
export function pixelCells(def: AnimDef, theme: string, state: string, ms: number, w: number, h: number): Cell[][] {
  const blank = (): Cell[][] => Array.from({ length: h }, () => Array.from({ length: w }, BLANK));
  const px = def.pixel;
  const st = pixelState(def, theme, state);
  if (!px || !st) return blank();
  const rows = st.frames[pixelFrame(def, theme, state, ms)!]!;
  const palette = st.palette.map((c) => parseInt(c.slice(1), 16));
  const at = (x: number, y: number): number | null => {
    const k = rows[y]?.[x];
    if (k === undefined || k === ".") return null;
    return palette[k.charCodeAt(0) - 97] ?? null;
  };

  if (h === 1) {
    const n = Math.max(px.size - 2, 1);
    const dotsX = w * 2;
    const span = (d: number, of: number): [number, number] => [1 + Math.floor((d * n) / of), 1 + Math.floor(((d + 1) * n) / of)];
    const out: Cell[] = [];
    for (let cx = 0; cx < w; cx += 1) {
      let bits = 0;
      const weights: [number, number][] = [];
      for (let dy = 0; dy < 4; dy += 1) {
        for (let ddx = 0; ddx < 2; ddx += 1) {
          const [x0, x1] = span(cx * 2 + ddx, dotsX);
          const [y0, y1] = span(dy, 4);
          let lit = 0;
          let all = 0;
          for (let y = y0; y < y1; y += 1) {
            for (let x = x0; x < x1; x += 1) {
              all += 1;
              const c = at(x, y);
              if (c === null) continue;
              lit += 1;
              const wt = luma(c) * luma(c) + 1;
              const hit = weights.find((p) => p[0] === c);
              if (hit) hit[1] += wt;
              else weights.push([c, wt]);
            }
          }
          if (all > 0 && lit * 10 >= all * 3) bits |= BRAILLE[dy]![ddx]!;
        }
      }
      let best: [number, number] | null = null;
      for (const p of weights) {
        if (best === null || p[1] > best[1] || (p[1] === best[1] && luma(p[0]) >= luma(best[0]))) best = p;
      }
      out.push(best === null || bits === 0 ? BLANK() : { ch: String.fromCodePoint(0x2800 + bits), fg: best[0] });
    }
    return [out];
  }

  return Array.from({ length: h }, (_, r) =>
    Array.from({ length: w }, (_, x): Cell => {
      const top = x < px.size ? at(x, r * 2) : null;
      const bot = x < px.size ? at(x, r * 2 + 1) : null;
      if (top !== null) return bot !== null ? { ch: "▀", fg: top, bg: bot } : { ch: "▀", fg: top };
      if (bot !== null) return { ch: "▄", fg: bot };
      return BLANK();
    }),
  );
}
