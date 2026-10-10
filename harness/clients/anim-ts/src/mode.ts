import type { Protocol } from "./detect.js";

/** What to draw with: the image, the pixel mark, or glyphs. */
export type Mode = { mode: "image"; protocol: Protocol } | { mode: "pixel" } | { mode: "glyphs" };

/**
 * Mono (no colour wanted) is glyphs even where images work; otherwise the best
 * the terminal can show: an image, then truecolor pixels, then glyphs.
 */
export function choose(protocol: Protocol | null, truecolor: boolean, mono: boolean): Mode {
  if (mono) return { mode: "glyphs" };
  if (protocol) return { mode: "image", protocol };
  return truecolor ? { mode: "pixel" } : { mode: "glyphs" };
}
