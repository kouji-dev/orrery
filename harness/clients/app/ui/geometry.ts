// Where everything is, in cells: the shell lays itself out from these numbers
// and tells the host where each view's block is, so the host draws the view
// there (decision 0146 §1: the blocks beside a tab are the person's).
import { computed } from "nsh";
import { away, cols, current, hiddenViews, innerTab, layoutMode, notice, paneShown, popup, rows, sizes, tabs, views, viewsHidden, type ViewInfo } from "./state.js";

/** The tabs' edge row, the title bar, the tab header and the rule under it. */
export const TOP = 4;

export interface Block {
  view: ViewInfo;
  /** Where the block is, its header and frame included. */
  x: number;
  y: number;
  w: number;
  h: number;
  side: "left" | "right" | "below" | "inner" | "tab" | "footer" | "popup";
  /** Every view of the block's pane when it holds several: its header lists them as tabs (decision 0160 §1). */
  tabs?: ViewInfo[];
}

export type Region = "left" | "right" | "below";
const PANE: Record<Region, ViewInfo["place"]> = { left: "pane.left", right: "pane.right", below: "below" };

/** Another tab needs you, or something to say: one row over the key bar. */
export const banner = computed(() => {
  if (notice() || layoutMode()) return true;
  const here = current();
  if (away(here)) return true;
  return tabs().some((t) => t !== here && t.status() === "needs-you");
});

/** The footer views (decision 0160 §6): one row each over the key bar, in the layout's order; `g` hides them too. */
export const footers = computed(() => {
  if (viewsHidden()) return [] as ViewInfo[];
  const hidden = hiddenViews();
  return views().filter((v) => v.place === "footer" && !hidden.includes(v.key));
});

export const bodyTop = TOP;
export const bodyHeight = computed(() => Math.max(1, rows() - TOP - 1 - (banner() ? 1 : 0) - footers().length));
/** Under 100 columns a side view becomes an inner tab (decision 0146 §4). */
export const narrow = computed(() => cols() < 100);

/** The views shown with the current tab, in the order the layout gave. */
export const shown = computed(() => {
  const tab = current();
  if (!tab || viewsHidden()) return [] as ViewInfo[];
  if (tab.kind === "view") return views().filter((v) => v.key === tab.viewKey);
  const hidden = hiddenViews();
  return views().filter((v) => v.place !== "tab" && v.place !== "footer" && v.place !== "popup" && !hidden.includes(v.key));
});

/** A pane's views, shown or not, in the layout's order. */
export function paneViews(r: Region): ViewInfo[] {
  return shown().filter((v) => v.place === PANE[r]);
}
/** The view a pane shows: the one picked, else its first. */
export function paneView(r: Region, list = paneViews(r)): ViewInfo | undefined {
  const key = paneShown()[r];
  return list.find((v) => v.key === key) ?? list[0];
}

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
  // Outside layout mode a pane is one block, its shown view (decision 0160 §1, §4).
  const one = (r: Region) => {
    const all = paneViews(r);
    if (layoutMode() || all.length < 2) return { list: all, tabs: undefined };
    return { list: [paneView(r, all)!], tabs: all };
  };
  const { list: below, tabs: belowTabs } = one("below");
  const belowH = below.length ? Math.min(size.below, Math.max(3, h - 4)) : 0;
  const sideH = h - belowH;
  const stack = (list: ViewInfo[], x: number, bw: number, side: "left" | "right", tabs?: ViewInfo[]) => {
    const each = Math.max(2, Math.floor(sideH / Math.max(1, list.length)));
    list.forEach((v, i) =>
      out.push({ view: v, x, y: top + i * each, w: bw, h: i === list.length - 1 ? sideH - i * each : each, side, tabs }),
    );
  };
  const { list: right, tabs: rightTabs } = one("right");
  const { list: left, tabs: leftTabs } = one("left");
  const rw = right.length ? Math.min(size.right, Math.floor(w / 2)) : 0;
  const lw = left.length ? Math.min(size.left, Math.floor(w / 3)) : 0;
  if (left.length) stack(left, 0, lw, "left", leftTabs);
  if (right.length) stack(right, w - rw, rw, "right", rightTabs);
  below.forEach((v, i) => {
    const bw = Math.floor(w / below.length);
    out.push({ view: v, x: i * bw, y: top + sideH, w: i === below.length - 1 ? w - i * bw : bw, h: belowH, side: "below", tabs: belowTabs });
  });
  return out;
});

/** One row each over the key bar, as wide as the screen (under the band when there is one). */
export const footerBlocks = computed<Block[]>(() => {
  const list = footers();
  return list.map((v, i) => ({ view: v, x: 0, y: rows() - 1 - list.length + i, w: cols(), h: 1, side: "footer" }));
});

/** The open popup, centred in the body, at most 90 × 18 cells; its title row is the shell's. */
export const popupBlock = computed<Block | null>(() => {
  const v = views().find((x) => x.key === popup());
  if (!v) return null;
  const body = bodyHeight();
  const w = Math.max(1, Math.min(90, cols() - 4));
  const h = Math.max(2, Math.min(18, body - 2));
  return { view: v, x: Math.floor((cols() - w) / 2), y: bodyTop + Math.max(0, Math.floor((body - h) / 2)), w, h, side: "popup" };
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
  // A one-row note over the view: a save that did not build or compile, or a build running.
  const stale = b.view.state === "stale" || b.view.state === "building" ? 1 : 0;
  switch (b.side) {
    case "right":
      return { x: b.x + 1, y: b.y + 1 + stale, w: b.w - 1, h: b.h - 1 - stale };
    case "left":
      return { x: b.x, y: b.y + 1 + stale, w: b.w - 1, h: b.h - 1 - stale };
    case "below":
      return { x: b.x, y: b.y + 2 + stale, w: b.w, h: b.h - 2 - stale };
    // Under the popup's title row.
    case "popup":
      return { x: b.x, y: b.y + 1 + stale, w: b.w, h: b.h - 1 - stale };
    // A view's own tab and an inner tab: the tab header is its header.
    default:
      return { x: b.x, y: b.y + stale, w: b.w, h: b.h - stale };
  }
}
