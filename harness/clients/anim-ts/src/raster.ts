import { createRequire } from "node:module";

/** Straight (non-premultiplied) RGBA, row-major, `w * h * 4` bytes. */
export interface Rgba {
  w: number;
  h: number;
  data: Uint8Array;
}

type ResvgModule = typeof import("@resvg/resvg-js");
let resvg: ResvgModule | undefined;

/**
 * `@resvg/resvg-js` is a native addon: loaded on first use, so a client whose
 * package lacks it (or whose platform has no build of it) still starts and
 * draws the pixel mark; the caller sees the throw and falls back.
 */
function load(): ResvgModule {
  resvg ??= createRequire(import.meta.url)("@resvg/resvg-js") as ResvgModule;
  return resvg;
}

/**
 * Render `svg` into a `w` x `h` transparent canvas, scaled to fit and centred.
 * Throws (with the parser's message) on a malformed SVG.
 */
export function rasterize(svg: string, w: number, h: number): Rgba {
  const data = new Uint8Array(Math.max(w, 0) * Math.max(h, 0) * 4);
  if (w <= 0 || h <= 0) return { w, h, data };
  const { Resvg } = load();
  let zoomed;
  try {
    // The root's own size: a `viewBox`, else `width` / `height`. No font is
    // loaded: loading the system's fonts costs about a second per render.
    const root = /<svg[\s>][^>]*>?/.exec(svg)?.[0] ?? "";
    const vb = /viewBox="\s*[-\d.]+[ ,]+[-\d.]+[ ,]+([\d.]+)[ ,]+([\d.]+)\s*"/.exec(root);
    const sw = Number(vb?.[1] ?? /\swidth="([\d.]+)/.exec(root)?.[1]);
    const sh = Number(vb?.[2] ?? /\sheight="([\d.]+)/.exec(root)?.[1]);
    const font = { loadSystemFonts: false };
    const zoom = sw > 0 && sh > 0 ? Math.min(w / sw, h / sh) : undefined;
    zoomed = new Resvg(svg, { font, ...(zoom ? { fitTo: { mode: "zoom" as const, value: zoom } } : {}) }).render();
  } catch (e) {
    throw new Error(`anim: cannot render the svg: ${String(e instanceof Error ? e.message : e)}`);
  }
  const rw = Math.min(zoomed.width, w);
  const rh = Math.min(zoomed.height, h);
  const ox = Math.floor((w - rw) / 2);
  const oy = Math.floor((h - rh) / 2);
  const src = zoomed.pixels;
  for (let y = 0; y < rh; y += 1) {
    for (let x = 0; x < rw; x += 1) {
      const s = (y * zoomed.width + x) * 4;
      const d = ((y + oy) * w + x + ox) * 4;
      const a = src[s + 3]!;
      // resvg hands back premultiplied colour.
      data[d] = a === 0 ? 0 : Math.min(255, Math.round((src[s]! * 255) / a));
      data[d + 1] = a === 0 ? 0 : Math.min(255, Math.round((src[s + 1]! * 255) / a));
      data[d + 2] = a === 0 ? 0 : Math.min(255, Math.round((src[s + 2]! * 255) / a));
      data[d + 3] = a;
    }
  }
  return { w, h, data };
}
