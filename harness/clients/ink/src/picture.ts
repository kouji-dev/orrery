/**
 * A catalog `image` as a picture where the terminal can show it (plan 42
 * audit, decision 0090), by ratatui's rule (`cells` `el::chart::image_lines`,
 * `ratatui/src/marks.rs`): Kitty takes `image/png` as it came, iTerm2 any
 * `image/`; Sixel and every other terminal draw its title and alt.
 *
 * The catalog reserves the picture's box as blank cells, its first row led by
 * a zero-width marker (`IMAGE_MARK<cols>x<rows>:<key>`), with a caption row
 * under it. {@link PictureLayer} writes the picture over each box whose rows
 * are all on screen, after each of Ink's paints.
 *
 * Limits:
 * - Sixel shows the alt: nothing here decodes a PNG or JPEG into pixels.
 * - No colour (mono) draws the alt, as ratatui.
 * - Only the full screen draws pictures; the box's rows must all be on screen
 *   and blank (an overlay or the input over them hides the picture).
 * - The 16 most recent images are kept: an older one still on screen is a
 *   blank box until it is drawn again.
 * - iTerm2 pictures are rewritten after every paint (Ink's repaint clears
 *   them); a large one costs that write each time.
 */

import { type Line, hfit, open, plain, segWidth, sp, t } from "@getorrery/cells";
import type { Protocol } from "@getorrery/anim";

type Image = Parameters<typeof open.image>[0];

/** The marker class a picture's box opens with: as `cells`' `IMAGE_MARK`. */
export const IMAGE_MARK = "\u{E030}img:";
/** The widest a picture's box is, in cells. */
const MAX_COLS = 32;

let shows: string[] = [];
const recent: [key: string, mime: string, data: string][] = [];

/** What this terminal draws, from the startup probe: Kitty PNG, iTerm2 any image, else nothing. */
export function showPictures(p: Protocol | null): void {
  shows = p === "kitty" ? ["image/png"] : p === "iterm2" ? ["image/"] : [];
}

/** The protocol pictures are written in, or `null` when none is shown. */
export function pictureProtocol(): "kitty" | "iterm2" | null {
  return shows[0] === "image/png" ? "kitty" : shows.length > 0 ? "iterm2" : null;
}

/** FNV-1a of the data: the box's key (never drawn). */
function remember(mime: string, data: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < data.length; i++) h = Math.imul(h ^ data.charCodeAt(i), 0x01000193);
  const key = (h >>> 0).toString(16);
  if (!recent.some(([k]) => k === key)) {
    if (recent.length >= 16) recent.shift();
    recent.push([key, mime, data]);
  }
  return key;
}

function kb(data: string): string {
  const bytes = Math.floor((data.replace(/=+$/, "").length * 3) / 4);
  return bytes >= 1024 * 1024 ? `${(bytes / (1024 * 1024)).toFixed(1)} MB` : `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

/** Its box in cells, as `cells`' `image_box`: 8 px a cell up to 32 and the width, rows by its aspect (a cell is twice as tall as wide). */
export function imageBox(pw: number | null | undefined, ph: number | null | undefined, w: number): [number, number] {
  const cols = Math.min(Math.max(pw != null ? Math.ceil(pw / 8) : MAX_COLS, 1), Math.min(MAX_COLS, Math.max(w, 1)));
  const aspect = pw != null && ph != null && pw > 0 ? ph / pw : 10 / 16;
  return [cols, Math.max(Math.round((cols * aspect) / 2), 1)];
}

/** An image's rows: its box and a caption where the terminal shows it, else `@getorrery/cells`' alt text. */
export function imageLines(k: Image, w: number, m: boolean): Line[] {
  if (m || k.data === "" || !shows.some((p) => k.mime.startsWith(p))) return open.image(k, w, m);
  const [cols, rows] = imageBox(k.w, k.h, w);
  const key = remember(k.mime, k.data);
  const dims = k.w != null && k.h != null ? ` · ${k.w}×${k.h}` : "";
  const out: Line[] = [[t("", `${IMAGE_MARK}${cols}x${rows}:${key}`), sp(cols)]];
  for (let i = 1; i < rows; i++) out.push([sp(cols)]);
  out.push(hfit([t(k.title ?? "image", "d"), t(`${dims} · ${kb(k.data)}`, "d")], w));
  return out;
}

/** A picture's box on the screen (0-based cells). */
export interface Pic {
  col: number;
  row: number;
  cols: number;
  rows: number;
  key: string;
}

/** The boxes in a frame whose rows are all on screen and blank under the marker. */
export function findPictures(frame: readonly Line[], width: number): Pic[] {
  const out: Pic[] = [];
  frame.forEach((line, row) => {
    let col = 0;
    for (const s of line) {
      const spec = s.k === "t" && s.cls.startsWith(IMAGE_MARK) ? s.cls.slice(IMAGE_MARK.length) : null;
      const m = spec ? /^(\d+)x(\d+):(.+)$/.exec(spec) : null;
      if (m) {
        const [cols, rows] = [Number(m[1]), Number(m[2])];
        const blank = (r: number) => (Array.from(plain(frame[r] ?? [])).slice(col, col + cols).join("").trim() === "");
        const inView = row + rows <= frame.length && col + cols <= width;
        if (inView && Array.from({ length: rows - 1 }, (_, i) => row + 1 + i).every(blank)) out.push({ col, row, cols, rows, key: m[3]! });
        return;
      }
      col += segWidth(s);
    }
  });
  return out;
}

const ESC = "\x1b";

/** Kitty: a PNG already in base64, in chunks of 4096, as `anim`'s `isKittypng_b64`. */
function kitty(b64: string, id: number, cols: number, rows: number): string {
  let out = "";
  for (let i = 0; i < b64.length || i === 0; i += 4096) {
    const more = i + 4096 < b64.length ? 1 : 0;
    const head = i === 0 ? `a=T,f=100,i=${id},p=1,c=${cols},r=${rows},C=1,q=2,m=${more}` : `m=${more},q=2`;
    out += `${ESC}_G${head};${b64.slice(i, i + 4096)}${ESC}\\`;
  }
  return out;
}

/** iTerm2: any image file already in base64, sized in cells, as `anim`'s `iterm2_b64`. */
function iterm2(b64: string, cols: number, rows: number): string {
  const size = Math.floor((b64.replace(/=+$/, "").length * 3) / 4);
  return `${ESC}]1337;File=inline=1;size=${size};width=${cols};height=${rows};preserveAspectRatio=1:${b64}\x07`;
}

const at = (col: number, row: number, seq: string) => `${ESC}7${ESC}[${row + 1};${col + 1}H${seq}${ESC}8`;

/**
 * Writes pictures over their boxes, after each paint of the stream it is
 * installed on. Its own writes go through `write`, which must not be the
 * wrapped stream (the mark's layer would then redraw on every picture).
 * Kitty pictures are written once per box and deleted when the box leaves
 * (ids from `0x4f40`, one a box, as ratatui).
 */
export class PictureLayer {
  boxes: Pic[] = [];
  private sent = new Map<number, string>();
  private pending = false;
  private off = false;

  constructor(private readonly o: { write: (s: string) => void; protocol: "kitty" | "iterm2" }) {}

  install(stream: { write: (...a: never[]) => boolean }): () => void {
    const orig = stream.write.bind(stream) as (...a: unknown[]) => boolean;
    (stream as { write: unknown }).write = (...a: unknown[]): boolean => {
      const r = orig(...a);
      if (!this.pending && !this.off) {
        this.pending = true;
        setImmediate(() => {
          this.pending = false;
          this.draw();
        });
      }
      return r;
    };
    return () => {
      this.off = true;
      (stream as { write: unknown }).write = orig;
      if (this.o.protocol === "kitty" && this.sent.size > 0) this.o.write([...this.sent.keys()].map((k) => `${ESC}_Ga=d,d=I,i=${0x4f40 + k},q=2${ESC}\\`).join(""));
      this.sent.clear();
    };
  }

  /** Write every box's picture (Kitty: only one that moved or changed); delete a Kitty one whose box left. */
  draw(): void {
    if (this.off) return;
    const isKitty = this.o.protocol === "kitty";
    let s = "";
    const now = new Map<number, string>();
    this.boxes.forEach((b, slot) => {
      const pic = recent.find(([k]) => k === b.key);
      if (!pic) return;
      const id = `${b.col},${b.row},${b.cols}x${b.rows}:${b.key}`;
      now.set(slot, id);
      if (isKitty && this.sent.get(slot) === id) return;
      s += at(b.col, b.row, isKitty ? kitty(pic[2], 0x4f40 + slot, b.cols, b.rows) : iterm2(pic[2], b.cols, b.rows));
    });
    if (isKitty) for (const k of this.sent.keys()) if (!now.has(k)) s += `${ESC}_Ga=d,d=I,i=${0x4f40 + k},q=2${ESC}\\`;
    this.sent = now;
    if (s !== "") this.o.write(`${ESC}[?2026h${s}${ESC}[?2026l`);
  }
}
