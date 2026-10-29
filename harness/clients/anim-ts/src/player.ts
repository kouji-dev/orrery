/** How a state plays (the definition's `AnimState`, or any like it). */
export interface Playing {
  fps: number;
  frames: number;
  loop: boolean;
  loopFrom?: number | null;
}

/**
 * The frame `ms` into a state. A loop wraps (back to `loopFrom` when an intro
 * plays once first); a one-shot holds its last frame.
 */
export function frameIndex(s: Playing, ms: number): number {
  if (s.frames <= 0 || s.fps <= 0) return 0;
  const n = Math.floor((Math.max(ms, 0) * s.fps) / 1000);
  if (!s.loop) return Math.min(n, s.frames - 1);
  if (n < s.frames) return n;
  const from = Math.min(s.loopFrom ?? 0, s.frames - 1);
  return from + ((n - s.frames) % (s.frames - from));
}

/** Encoded frames by key; a resize or theme change makes new keys, and `retain` drops the stale ones. */
export class FrameCache {
  private readonly map = new Map<string, string>();

  get size(): number {
    return this.map.size;
  }

  getOrBuild(key: string, build: () => string): string {
    let v = this.map.get(key);
    if (v === undefined) {
      v = build();
      this.map.set(key, v);
    }
    return v;
  }

  retain(keep: (key: string) => boolean): void {
    for (const k of this.map.keys()) if (!keep(k)) this.map.delete(k);
  }

  clear(): void {
    this.map.clear();
  }
}
