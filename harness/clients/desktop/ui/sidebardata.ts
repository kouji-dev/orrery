// The sidebar's sections with no drawing and no imports (decision 0191, board `#sidebar-sections`; node runs it as it
// is, `sidebardata.test.ts`): how tall each section's content is, and where the host draws each view.

/** A section's header (`--desk-rail-head-h`) and the 1-point rule between it and the folders. */
export const SECTION_HEAD = 28;
export const SECTION_RULE = 1;
/** The name of a group of folders (decision 0223). */
export const GROUP_HEAD = 24;

/** A sidebar view as the shell lists it (`state.ts` `ViewInfo`): its place, its height, folded or not. */
export interface Ask {
  key: string;
  at: "top" | "bottom";
  /** `"30%"` of the sidebar or `"240px"`; anything else is the default, 25%. */
  height?: string;
  folded: boolean;
}

/** What a height asks for in points, in a sidebar `total` tall (whole points: the host takes no fractions). */
export function wanted(height: string | undefined, total: number): number {
  const m = /^\s*(\d+)\s*(%|px)\s*$/.exec(height ?? "");
  if (m && m[2] === "px") return Number(m[1]);
  return Math.round((total * (m ? Number(m[1]) : 25)) / 100);
}

/**
 * Each section's content height, in `asks`' order: its own when there is room, 0 folded. The folders keep `keep`
 * points (their header and three rows); when the sections ask for more than the rest, each is cut by the same share.
 */
export function heights(total: number, asks: Ask[], keep: number): number[] {
  const want = asks.map((a) => (a.folded ? 0 : wanted(a.height, total)));
  const room = Math.max(0, total - keep - asks.length * (SECTION_HEAD + SECTION_RULE));
  const sum = want.reduce((s, h) => s + h, 0);
  if (sum <= room) return want;
  return want.map((h) => Math.floor((h * room) / sum));
}

/** A view's rectangle in the window's points. */
export interface Placed {
  key: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

/**
 * Where each open section's view goes: the top ones down from `top` (header, content, rule), the bottom ones up from
 * `top + total` (rule, header, content), `w` wide from the window's left edge. A folded or empty one has none.
 */
export function places(top: number, total: number, w: number, asks: Ask[], hs: number[]): Placed[] {
  const out: Placed[] = [];
  let y = top;
  asks.forEach((a, i) => {
    if (a.at !== "top") return;
    y += SECTION_HEAD;
    if (hs[i] > 0) out.push({ key: a.key, x: 0, y, w, h: hs[i] });
    y += hs[i] + SECTION_RULE;
  });
  let end = top + total;
  for (let i = asks.length - 1; i >= 0; i--) {
    if (asks[i].at !== "bottom") continue;
    end -= hs[i];
    if (hs[i] > 0) out.push({ key: asks[i].key, x: 0, y: end, w, h: hs[i] });
    end -= SECTION_HEAD + SECTION_RULE;
  }
  return out;
}
