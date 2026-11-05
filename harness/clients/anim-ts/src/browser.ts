/**
 * `@getorrery/anim/browser`: the same component for a page (decision 0043,
 * platform plan 05).
 *
 * A browser draws SVG itself, so the image path is the definition's template
 * filled per frame ([`svgFor`]) and shown as is: no `resvg`, no `zlib`, no
 * terminal protocol. Pixel and glyph fallbacks are the same functions the
 * terminal uses. Nothing here imports from `node:`.
 *
 * - [`chooseBrowser`]: svg, or glyphs when mono.
 * - [`frameAt`] / [`svgAt`]: which frame, and its SVG, `ms` into a state.
 * - [`svgDataUrl`]: an SVG as an `<img>` source. An `<img>` never runs script,
 *   and gradient ids in one frame cannot collide with another's.
 * - [`AnimPlayer`]: plays a state on a timer at the state's own fps, calling
 *   back only when the frame changes.
 */

import type { AnimDef } from "@getorrery/protocol";

import { glyphAt } from "./fallback.js";
import { type Playing, frameIndex } from "./player.js";
import { stateOf, svgFor } from "./svg.js";

export { type Cell, glyphAt, pixelCells } from "./fallback.js";
export { type Mode, choose } from "./mode.js";
export { FrameCache, type Playing, frameIndex } from "./player.js";
export { stateOf, svgFor, themeOf } from "./svg.js";

/** What a page draws with: the SVG itself, or glyphs (mono, or no definition frames). */
export type BrowserMode = { mode: "svg" } | { mode: "glyphs" };

/** Mono is glyphs, as in a terminal; otherwise the SVG. */
export function chooseBrowser(mono: boolean): BrowserMode {
  return mono ? { mode: "glyphs" } : { mode: "svg" };
}

/** How `state` plays, after the same fallback `svgFor` uses (`idle`, then the first). */
export function playing(def: AnimDef, state: string): Playing {
  const s = def.states[stateOf(def, state)];
  return s ? { fps: s.fps, frames: s.frames, loop: s.loop, loopFrom: s.loopFrom ?? null } : { fps: 0, frames: 0, loop: false };
}

/** The frame `ms` into `state`. */
export function frameAt(def: AnimDef, state: string, ms: number): number {
  return frameIndex(playing(def, state), ms);
}

/** The SVG `ms` into `state`, in `theme`, drawn at `px` (the smaller side, CSS pixels). */
export function svgAt(def: AnimDef, theme: string, state: string, ms: number, px?: number): string {
  return svgFor(def, theme, state, frameAt(def, state, ms), px);
}

/** An SVG as a `data:` URL for an `<img>`. */
export function svgDataUrl(svg: string): string {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

/** Milliseconds from `ms` until the frame changes, or `null` when it never will (a one-shot at its end, or a still). */
export function msToNext(p: Playing, ms: number): number | null {
  if (p.fps <= 0 || p.frames <= 1) return null;
  const at = Math.max(ms, 0);
  const n = Math.floor((at * p.fps) / 1000);
  if (!p.loop && n >= p.frames - 1) return null;
  const next = ((n + 1) * 1000) / p.fps;
  return Math.max(1, Math.ceil(next - at));
}

/** What a player shows. */
export interface AnimFrame {
  state: string;
  index: number;
  /** The SVG, in `svg` mode. */
  svg: string | null;
  /** The glyph, in `glyphs` mode. */
  glyph: string | null;
}

/** A timer, so a test (or a page that wants `requestAnimationFrame`) can bring its own. */
export interface Scheduler {
  now(): number;
  after(ms: number, run: () => void): () => void;
}

const realScheduler: Scheduler = {
  now: () => (typeof performance !== "undefined" ? performance.now() : Date.now()),
  after: (ms, run) => {
    const id = setTimeout(run, ms);
    return () => clearTimeout(id);
  },
};

export interface AnimPlayerOptions {
  theme?: string;
  /** The size it is drawn at, in CSS pixels (picks the definition's size entry). */
  px?: number;
  mode?: BrowserMode;
  /** Hold the last frame: the page asked for reduced motion. */
  still?: boolean;
  scheduler?: Scheduler;
}

/**
 * Plays one definition. `onFrame` is called with the first frame at once, then
 * only when the frame changes — at the state's fps, never faster, and not at
 * all while it holds.
 */
export class AnimPlayer {
  private state: string;
  private started: number;
  private cancel: (() => void) | null = null;
  private last: string | null = null;
  private readonly scheduler: Scheduler;
  private theme: string;
  private readonly px: number | undefined;
  private mode: BrowserMode;
  private still: boolean;

  constructor(
    private readonly def: AnimDef,
    state: string,
    private readonly onFrame: (frame: AnimFrame) => void,
    options: AnimPlayerOptions = {},
  ) {
    this.scheduler = options.scheduler ?? realScheduler;
    this.theme = options.theme ?? "graphite";
    this.px = options.px;
    this.mode = options.mode ?? { mode: "svg" };
    this.still = options.still ?? false;
    this.state = stateOf(def, state);
    this.started = this.scheduler.now();
    this.tick();
  }

  /** Play another state from its first frame. The same state keeps playing. */
  setState(state: string): void {
    const next = stateOf(this.def, state);
    if (next === this.state) return;
    this.state = next;
    this.started = this.scheduler.now();
    this.restart();
  }

  /** Redraw in another theme, keeping the time. */
  setTheme(theme: string): void {
    if (theme === this.theme) return;
    this.theme = theme;
    this.restart();
  }

  setStill(still: boolean): void {
    if (still === this.still) return;
    this.still = still;
    this.restart();
  }

  setMode(mode: BrowserMode): void {
    this.mode = mode;
    this.restart();
  }

  /** The frame now, without waiting for the timer. */
  current(): AnimFrame {
    const ms = this.still ? 0 : this.scheduler.now() - this.started;
    // Still holds the last frame: a state's end is its rest, and `loading` starts blank.
    const index = this.still ? Math.max(0, (this.def.states[this.state]?.frames ?? 1) - 1) : frameAt(this.def, this.state, ms);
    return this.mode.mode === "glyphs"
      ? { state: this.state, index, svg: null, glyph: glyphAt(this.def, this.state, ms) }
      : { state: this.state, index, svg: svgFor(this.def, this.theme, this.state, index, this.px), glyph: null };
  }

  /** Stop the timer. */
  destroy(): void {
    this.cancel?.();
    this.cancel = null;
  }

  private restart(): void {
    this.destroy();
    this.last = null;
    this.tick();
  }

  private tick(): void {
    this.cancel = null;
    const f = this.current();
    const key = `${f.state}|${f.index}|${f.svg === null ? f.glyph : this.theme}`;
    if (key !== this.last) {
      this.last = key;
      this.onFrame(f);
    }
    if (this.still) return;
    const ms = this.scheduler.now() - this.started;
    let wait: number | null;
    if (this.mode.mode === "glyphs") {
      const g = this.def.glyphs?.[this.state] ?? this.def.glyphs?.["idle"] ?? Object.values(this.def.glyphs ?? {})[0];
      wait = g && g.frames.length > 1 ? Math.max(1, g.ms - (ms % Math.max(g.ms, 1))) : null;
    } else {
      wait = msToNext(playing(this.def, this.state), ms);
    }
    if (wait !== null) this.cancel = this.scheduler.after(wait, () => this.tick());
  }
}
