// Where everything is, in cells: the shell lays itself out from these numbers
// and tells the host where each view's block is, so the host draws the view
// there (decision 0146 §1: the blocks beside a tab are the person's).
import { computed } from "nsh";
import { away, cols, current, hiddenViews, innerTab, layoutMode, notice, rows, sizes, tabs, views, viewsHidden, type ViewInfo } from "./state.js";

/** Title bar, tab header and the rule under it. */
export const TOP = 3;

export interface Block {
  view: ViewInfo;
  /** Where the block is, its header and frame included. */
  x: number;
  y: number;
  w: number;
  h: number;
  side: "left" | "right" | "below" | "inner" | "tab";
}

/** Another tab needs you, or something to say: one row over the key bar. */
export const banner = computed(() => {
  if (notice() || layoutMode()) return true;
  const here = current();
  if (away(here)) return true;
  return tabs().some((t) => t !== here && t.status() === "needs-you");
});

export const bodyTop = TOP;
export const bodyHeight = computed(() => Math.max(1, rows() - TOP - 1 - (banner() ? 1 : 0)));
/** Under 100 columns a side view becomes an inner tab (decision 0146 §4). */
export const narrow = computed(() => cols() < 100);

/** The views shown with the current tab, in the order the layout gave. */
export const shown = computed(() => {
  const tab = current();
  if (!tab || viewsHidden()) return [] as ViewInfo[];
  if (tab.kind === "view") return views().filter((v) => v.key === tab.viewKey);
  const hidden = hiddenViews();
  return views().filter((v) => v.place !== "tab" && !hidden.includes(v.key));
});

/** The inner tabs of a narrow agent tab: the terminal, then each side view. */
export const inner = computed(() => (narrow() && current()?.kind === "agent" ? shown() : []));

/** Every block on screen. */
export const blocks = computed<Block[]>(() => {
  const tab = current();
  const top = bodyTop;
  const h = bodyHeight();
  const w = cols();
  if (!tab) return [];
  if (tab.kind === "view") {
    const v = shown()[0];
    return v ? [{ view: v, x: 0, y: top, w, h, side: "tab" }] : [];
  }
  if (narrow()) {
    // The inner tab row and its rule take two rows.
    const v = inner().find((v) => v.key === innerTab());
    return v ? [{ view: v, x: 0, y: top + 2, w, h: Math.max(1, h - 2), side: "inner" }] : [];
  }
  const size = sizes();
  const out: Block[] = [];
  const below = shown().filter((v) => v.place === "below");
  const belowH = below.length ? Math.min(size.below, Math.max(3, h - 4)) : 0;
  const sideH = h - belowH;
  const stack = (list: ViewInfo[], x: number, bw: number, side: "left" | "right") => {
    const each = Math.max(2, Math.floor(sideH / Math.max(1, list.length)));
    list.forEach((v, i) =>
      out.push({ view: v, x, y: top + i * each, w: bw, h: i === list.length - 1 ? sideH - i * each : each, side }),
    );
  };
  const right = shown().filter((v) => v.place === "pane.right");
  const left = shown().filter((v) => v.place === "pane.left");
  const rw = right.length ? Math.min(size.right, Math.floor(w / 2)) : 0;
  const lw = left.length ? Math.min(size.left, Math.floor(w / 3)) : 0;
  if (left.length) stack(left, 0, lw, "left");
  if (right.length) stack(right, w - rw, rw, "right");
  below.forEach((v, i) => {
    const bw = Math.floor(w / below.length);
    out.push({ view: v, x: i * bw, y: top + sideH, w: i === below.length - 1 ? w - i * bw : bw, h: belowH, side: "below" });
  });
  return out;
});

/** The columns the agent's terminal keeps beside the side blocks. */
export const terminalBox = computed(() => {
  const bs = blocks();
  const left = bs.filter((b) => b.side === "left").reduce((m, b) => Math.max(m, b.w), 0);
  const right = bs.filter((b) => b.side === "right").reduce((m, b) => Math.max(m, b.w), 0);
  const below = bs.filter((b) => b.side === "below").reduce((m, b) => Math.max(m, b.h), 0);
  const narrowRows = inner().length ? 2 : 0;
  return { x: left, w: Math.max(1, cols() - left - right), h: Math.max(1, bodyHeight() - below - narrowRows) };
});

/**
 * The part of a block the view draws in: under its header, inside its frame
 * (a side block's border column, the rule over a block below). A block whose
 * view is stopped or refused has none: the shell draws its state there.
 */
export function viewArea(b: Block): { x: number; y: number; w: number; h: number } | null {
  if (b.view.state === "stopped" || b.view.state === "refused" || b.view.state === "consent") return null;
  const stale = b.view.state === "stale" ? 1 : 0;
  switch (b.side) {
    case "right":
      return { x: b.x + 1, y: b.y + 1 + stale, w: b.w - 1, h: b.h - 1 - stale };
    case "left":
      return { x: b.x, y: b.y + 1 + stale, w: b.w - 1, h: b.h - 1 - stale };
    case "below":
      return { x: b.x, y: b.y + 2 + stale, w: b.w, h: b.h - 2 - stale };
    // A view's own tab and an inner tab: the tab header is its header.
    default:
      return { x: b.x, y: b.y + stale, w: b.w, h: b.h - stale };
  }
}
