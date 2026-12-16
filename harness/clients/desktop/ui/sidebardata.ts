// The sidebar's sections with no drawing and no imports (decision 0191, board `#sidebar-sections`; node runs it as it
// is, `sidebardata.test.ts`): how tall each section's content is, and where the host draws each view.

/** A section's header (`--desk-rail-head-h`) and the 1-point rule between it and the folders. */
export const SECTION_HEAD = 28;
export const SECTION_RULE = 1;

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

/** Throws on the first wrong answer: `sidebardata.test.ts` runs it under node. */
export function selfCheck(): void {
  const eq = (a: unknown, b: unknown, what: string) => {
    if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
  };
  const KEEP = 116;
  eq([wanted("30%", 560), wanted("240px", 560), wanted(undefined, 560), wanted("tall", 560), wanted("25%", 561)], [168, 240, 140, 140, 140], "wanted: %, px, the default");

  const top: Ask = { key: "backlog:list", at: "top", folded: false };
  const bottom: Ask = { key: "prs:list", at: "bottom", height: "140px", folded: false };
  eq(heights(560, [], KEEP), [], "no section");
  eq(heights(560, [top, bottom], KEEP), [140, 140], "both open: their own heights (board 01)");
  eq(heights(560, [{ ...top, folded: true }, { ...bottom, folded: true }], KEEP), [0, 0], "folded: the header only (board 02)");
  // 320 tall: 320 - 116 - 2 * 29 = 146 for 80 + 140 asked: each cut by the same share, whole points.
  const short = heights(320, [top, bottom], KEEP);
  eq(short, [53, 92], "a short window: the same share each (board 04)");
  eq(short[0] + short[1] <= 146 && 320 - short[0] - short[1] - 58 >= KEEP, true, "the folders keep three rows");
  eq(heights(100, [top], KEEP), [0], "no room at all: nothing, never below zero");

  eq(places(32, 560, 251, [top, bottom], [140, 140]), [
    { key: "backlog:list", x: 0, y: 60, w: 251, h: 140 },
    { key: "prs:list", x: 0, y: 452, w: 251, h: 140 },
  ], "under its header at the top; at the very bottom");
  const two: Ask[] = [top, { key: "machines:list", at: "top", folded: true }, { key: "notes:list", at: "top", height: "50px", folded: false }];
  eq(places(32, 560, 251, two, [112, 0, 50]).map((p) => [p.key, p.y]), [["backlog:list", 60], ["notes:list", 32 + 29 + 112 + 29 + 28]], "stacked in order, a folded one's header only (board 03)");
}
