import type { AnimDef } from "@getorrery/protocol";

import { atCell, backgroundOf, flatten, iterm2, kitty, kittyDelete, kittyDeleteAll, sixel } from "./encode.js";
import type { Protocol } from "./detect.js";
import { pictureFrame, spriteImage } from "./fallback.js";
import { FrameCache, frameIndex } from "./player.js";
import { rasterize } from "./raster.js";
import { stateOf, svgFor, themeOf } from "./svg.js";

/** A cell box on the screen (0-based) and what plays in it. */
export interface Box {
  def: AnimDef;
  theme: string;
  state: string;
  col: number;
  row: number;
  w: number;
  h: number;
}

/** How many times over a one-row box is rasterised where the terminal scales. */
export const HD_SCALE = 4;

export interface LayerOpts {
  /** Where the sequences go: the terminal's stdout. */
  write: (s: string) => boolean;
  protocol: Protocol;
  /** Cell size in pixels. */
  cellPx: { w: number; h: number };
  /** The screen's size in cells; a box not wholly inside it is skipped. */
  screen: () => { cols: number; rows: number };
  /** The cap on the clock, frames per second (default 12). */
  fps?: number;
  /** A rasteriser or encoder failure, once per frame; the box draws nothing. */
  onError?: (e: unknown) => void;
}

/**
 * Draws images over a TUI's cell boxes, out of band.
 *
 * The TUI reserves each box as blank cells and tells the layer where they are
 * (`boxes`). After every write the TUI makes (its erase and repaint blanks the
 * cells the image sits on), the layer writes the current frame into every box
 * (save cursor, move, image, restore, all inside a synchronized-output
 * bracket), and on its own clock while any box is visible. A box not wholly on
 * screen is skipped; a Kitty placement whose box left is deleted. A box of more
 * than one row (the banner's mark) plays the definition's fine pixel frames
 * (`pixelFine`, else `pixel`), nearest-neighbour by a whole number, when it has them. A one-row box (the status line's) is the
 * vector, rasterised at `HD_SCALE` times the box where the terminal scales a
 * picture down (Kitty, iTerm2); Sixel cannot, so native pixels.
 */
export class ImageLayer {
  private list: Box[] = [];
  private readonly cache = new FrameCache();
  private timer: ReturnType<typeof setInterval> | undefined;
  private installed = false;
  private disposed = false;
  private pending = false;
  private drawing = false;
  private dirty = true;
  private shown = new Set<number>();
  private last = "";
  private readonly failed = new Set<string>();
  private readonly t0 = Date.now();
  private readonly fps: number;

  constructor(private readonly opts: LayerOpts) {
    this.fps = opts.fps ?? 12;
  }

  get boxes(): Box[] {
    return this.list;
  }

  /** Where the boxes are in the TUI's current frame. The clock runs only while there is one. */
  set boxes(b: Box[]) {
    this.list = b;
    this.sync();
  }

  /** Whether the layer's own clock is running. */
  get ticking(): boolean {
    return this.timer !== undefined;
  }

  /** How many encoded frames are held. */
  get cached(): number {
    return this.cache.size;
  }

  private sync(): void {
    const want = this.installed && this.list.length > 0;
    if (want && !this.timer) {
      this.timer = setInterval(() => this.tick(), Math.ceil(1000 / this.fps));
      this.timer.unref?.();
    } else if (!want && this.timer) {
      clearInterval(this.timer);
      this.timer = undefined;
    }
  }

  /** Wrap the stream's `write` so each of the TUI's paints is followed by one redraw. Returns the undo. */
  install(stream: { write: (...a: never[]) => boolean }): () => void {
    const orig = stream.write.bind(stream) as (...a: unknown[]) => boolean;
    (stream as { write: unknown }).write = (...a: unknown[]): boolean => {
      const r = orig(...a);
      if (!this.drawing) {
        this.dirty = true;
        this.schedule();
      }
      return r;
    };
    this.installed = true;
    this.sync();
    return () => {
      this.installed = false;
      this.disposed = true;
      this.sync();
      (stream as { write: unknown }).write = orig;
      this.clear();
    };
  }

  private schedule(): void {
    if (this.pending) return;
    this.pending = true;
    setImmediate(() => {
      this.pending = false;
      this.draw();
    });
  }

  /** The clock: redraw when a frame changed since the last draw, or after the TUI wrote. */
  private tick(): void {
    const ms = Date.now() - this.t0;
    const key = this.list.map((b) => `${b.col},${b.row},${this.frameOf(b, ms)}`).join("|");
    if (!this.dirty && key === this.last) return;
    this.draw(ms);
  }

  private frameOf(b: Box, ms: number): number {
    const px = b.h > 1 ? pictureFrame(b.def, b.theme, b.state, ms) : null;
    if (px !== null) return px;
    const spec = b.def.states[stateOf(b.def, b.state)];
    return spec ? frameIndex(spec, ms) : 0;
  }

  private fits(b: Box): boolean {
    const { cols, rows } = this.opts.screen();
    return b.w > 0 && b.h > 0 && b.col >= 0 && b.row >= 0 && b.col + b.w <= cols && b.row + b.h <= rows;
  }

  private sequence(b: Box, slot: number, frame: number): string | null {
    const { protocol, cellPx } = this.opts;
    const pw = b.w * cellPx.w;
    const ph = b.h * cellPx.h;
    const theme = themeOf(b.def, b.theme).name;
    const state = stateOf(b.def, b.state);
    const scale = b.h === 1 && protocol !== "sixel" ? HD_SCALE : 1;
    const key = `${b.def.id}|${theme}|${state}|${frame}|${pw * scale}x${ph * scale}|${protocol}|${protocol === "kitty" ? slot : 0}`;
    if (this.failed.has(key)) return null;
    try {
      return this.cache.getOrBuild(key, () => {
        const sprite = b.h > 1 ? spriteImage(b.def, theme, state, frame, pw, ph) : null;
        // The size entry goes by what is displayed, not by what is rasterised.
        const img = sprite ?? rasterize(svgFor(b.def, theme, state, frame, Math.min(pw, ph)), pw * scale, ph * scale);
        return protocol === "sixel" ? sixel(flatten(img, backgroundOf(theme))) : protocol === "kitty" ? kitty(img, slot + 1, b.w, b.h) : iterm2(img, b.w, b.h);
      });
    } catch (e) {
      this.failed.add(key);
      this.opts.onError?.(e);
      return null;
    }
  }

  /** Write the image into every box that fits: save cursor, move, draw, restore. `ms` is the clock; default is now. */
  draw(ms = Date.now() - this.t0): void {
    if (this.disposed) return;
    this.dirty = false;
    let s = "";
    const drawn = new Set<number>();
    const keys: string[] = [];
    this.list.forEach((b, slot) => {
      const frame = this.frameOf(b, ms);
      keys.push(`${b.col},${b.row},${frame}`);
      if (!this.fits(b)) return;
      const seq = this.sequence(b, slot, frame);
      if (seq === null) return;
      s += atCell(b.col, b.row, seq);
      drawn.add(slot);
    });
    this.last = keys.join("|");
    // Kitty keeps a placement until it is deleted; sixel and iTerm2 pixels are
    // overwritten by the TUI's blank cells.
    if (this.opts.protocol === "kitty") for (const slot of this.shown) if (!drawn.has(slot)) s += kittyDelete(slot + 1);
    this.shown = drawn;
    if (s === "") return;
    this.drawing = true;
    try {
      this.opts.write(`\x1b[?2026h${s}\x1b[?2026l`);
    } finally {
      this.drawing = false;
    }
  }

  /** Remove what the layer put on screen. */
  clear(): void {
    this.shown = new Set();
    if (this.opts.protocol === "kitty") this.opts.write(kittyDeleteAll());
  }
}
