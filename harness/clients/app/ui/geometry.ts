// Where everything is, in cells: the shell lays itself out from these numbers
// and tells the host where each view's block is, so the host draws the view
// there (decision 0146 §1: the blocks beside a tab are the person's).
import { computed } from "nsh";
import { current, hiddenViews, paneShown, views, viewsHidden, type ViewInfo } from "./state.js";

export type Region = "left" | "right" | "below";
const PANE: Record<Region, ViewInfo["place"]> = { left: "pane.left", right: "pane.right", below: "below" };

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
