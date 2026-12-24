// Where the views are (decision 0146 §2): the person places them, a view never places itself. What is saved goes to
// `[layout]` and `[layout.size]` of config-ade.toml (the host's `orrery.layout`).
import { call, explain, post } from "./orrery.js";
import { hiddenViews, paneShown, say, sizes, viewFocus, views, type ViewInfo } from "./state.js";
import { paneView, paneViews } from "./geometry.js";

type Region = "left" | "right" | "below";
const PANES: Region[] = ["right", "left", "below"];

let before: { views: ViewInfo[]; sizes: { right: number; left: number; below: number }; hidden: string[] } | null = null;

export function region(v: ViewInfo): Region {
  return v.place === "pane.left" ? "left" : v.place === "below" ? "below" : "right";
}

/** Writes the layout as it is now to config-ade.toml (`[layout]`); `said` starts the line that names the file. */
export function save(said: string) {
  // Only the panes are the layout's: a tab, footer or popup view keeps its manifest's place.
  const placed = views().filter((v) => v.place === "pane.left" || v.place === "pane.right" || v.place === "below");
  const draft = {
    right: placed.filter((v) => region(v) === "right").map((v) => v.key),
    left: placed.filter((v) => region(v) === "left").map((v) => v.key),
    below: placed.filter((v) => region(v) === "below").map((v) => v.key),
    size: sizes(),
    hidden: hiddenViews(),
  };
  write(draft, said);
}

/** Writes a draft (`right`, `left`, `below`, `size`, `hidden`) as `save` does; refused, `undo` puts the screen back. */
export function write(draft: object, said: string, undo?: () => void) {
  call<{ file: string }>("layout", draft).then(
    (r) => say(`✓ ${said} ${r?.file ?? "config-ade.toml"}`),
    (e) => {
      undo?.();
      say(`✗ ${explain(e)}${undo ? " (the layout is back as it was: fix that, then try again)" : ""}`);
    },
  );
}

export function done() {
  save("Layout saved to");
}

/** Commands' `Show <view>`: back on screen, and out of `[layout] hidden`. */
export function showView(key: string) {
  const v = views().find((x) => x.key === key);
  hiddenViews.update((h) => h.filter((k) => k !== key));
  save(`${v?.title ?? key} shown again; saved to`);
}

/** A block's ✕: that view alone off screen, into `[layout] hidden`; `ctrl+space g` brings it back. */
export function hideView(key: string) {
  const v = views().find((x) => x.key === key);
  // The pane shows its next view in place of the hidden one (decision 0160 §1).
  if (v) {
    const r = region(v);
    const list = paneViews(r);
    const i = list.findIndex((x) => x.key === key);
    if (list.length > 1 && paneView(r, list)?.key === key) showInPane(r, list[(i + 1) % list.length].key);
  }
  if (viewFocus() === key) {
    viewFocus.set(null);
    post("viewFocus", { key: null });
  }
  hiddenViews.update((h) => (h.includes(key) ? h : [...h, key]));
  save(`${v?.title ?? key} hidden (ctrl+space g shows every view); saved to`);
}

/** A pane's tab pressed, or `]` / `[`: that view shown; the keys follow it when the one put away had them. */
export function showInPane(r: Region, key: string) {
  const was = paneView(r);
  paneShown.update((m) => ({ ...m, [r]: key }));
  if (was && was.key !== key && viewFocus() === was.key) {
    viewFocus.set(key);
    post("viewFocus", { key });
  }
}

/** `ctrl+space ]` / `[` (decision 0160 §2): the pane whose view has the keys, else the first that holds several. */
export function cyclePane(by: number) {
  const r = PANES.find((p) => paneViews(p).some((v) => v.key === viewFocus())) ?? PANES.find((p) => paneViews(p).length > 1);
  const list = r ? paneViews(r) : [];
  if (!r || list.length < 2) return say("No pane here holds more than one view: ctrl+space ] and [ switch between them.");
  const i = Math.max(0, list.findIndex((v) => v.key === paneView(r, list)?.key));
  showInPane(r, list[(i + by + list.length) % list.length].key);
}

/** `ctrl+space g`: every view back when any is hidden; else all of them off screen for now. */
export function toggleViews(allHidden: { (): boolean; set(v: boolean): void }) {
  if (allHidden() || hiddenViews().length) {
    const some = hiddenViews().length > 0;
    allHidden.set(false);
    if (some) {
      hiddenViews.set([]);
      save("Every view shown again; saved to");
    }
    return;
  }
  allHidden.set(true);
  say("Views hidden: ctrl+space g shows them again.");
}

/** The views `[layout] hidden` lists, as the host says. */
export function syncHidden(list: ViewInfo[]) {
  hiddenViews.set(list.filter((v) => v.hidden).map((v) => v.key));
}

/** Esc: everything as it was before layout mode. */
export function undo() {
  if (before) {
    views.set(before.views);
    sizes.set(before.sizes);
    hiddenViews.set(before.hidden);
  }
  before = null;
}
