// Layout mode (decision 0146 §2, design: layout): the person moves the views
// beside a tab; a view never places itself. The moves change a draft drawn
// at once; Done writes `[layout]` and `[layout.size]` to config-ade.toml (the
// host's `orrery.layout`), Esc puts everything back as it was.
import { cleanup, keymap, Text, View } from "nsh";
import { call, explain, post } from "./orrery.js";
import { C, CH, CW, cols, hiddenViews, layoutMode, layoutPick, paneShown, say, sizes, viewFocus, views, type ViewInfo } from "./state.js";
import { paneView, paneViews, shown } from "./geometry.js";
import { Gap } from "./panels.js";
import { Button } from "./sdk/ui.js";

type Region = "left" | "right" | "below";
const PANES: Region[] = ["right", "left", "below"];
const PLACE: Record<Region, ViewInfo["place"]> = { left: "pane.left", right: "pane.right", below: "below" };

let before: { views: ViewInfo[]; sizes: { right: number; left: number; below: number }; hidden: string[] } | null = null;

export function region(v: ViewInfo): Region {
  return v.place === "pane.left" ? "left" : v.place === "below" ? "below" : "right";
}

const picked = () => views().find((v) => v.key === layoutPick());

/** Starts layout mode on the focused block; says why when there is none. */
export function enterLayout(): string | null {
  const list = shown();
  if (!list.length) return "No view beside this tab to lay out: add one on the Extensions screen (ctrl+space e).";
  before = { views: views(), sizes: { ...sizes() }, hidden: hiddenViews() };
  layoutPick.set(list.find((v) => v.key === viewFocus())?.key ?? list[0].key);
  // The keys are the shell's while the blocks are outlined.
  viewFocus.set(null);
  post("viewFocus", { key: null });
  layoutMode.set(true);
  return null;
}

function move(to: Region) {
  const key = layoutPick();
  // Appended: it goes last among its new neighbours.
  views.update((list) => {
    const v = list.find((x) => x.key === key);
    return v ? [...list.filter((x) => x.key !== key), { ...v, place: PLACE[to] }] : list;
  });
}

function resize(by: number) {
  const v = picked();
  if (!v) return;
  const r = region(v);
  const max = r === "below" ? 40 : 120;
  sizes.update((s) => ({ ...s, [r]: Math.max(3, Math.min(max, s[r] + by)) }));
}

function hide() {
  const key = layoutPick();
  if (!key) return;
  hiddenViews.update((h) => [...h, key]);
  const next = shown()[0];
  if (next) layoutPick.set(next.key);
  else done();
}

function next() {
  const list = shown();
  const i = list.findIndex((v) => v.key === layoutPick());
  if (list.length) layoutPick.set(list[(i + 1) % list.length].key);
}

/** Writes the layout as drawn now: every view beside a tab, by region, in order; the hidden ones too. */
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
  layoutMode.set(false);
  before = null;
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

/** The views `[layout] hidden` lists, as the host says (not while layout mode drafts). */
export function syncHidden(list: ViewInfo[]) {
  if (!layoutMode()) hiddenViews.set(list.filter((v) => v.hidden).map((v) => v.key));
}

/** Esc: everything as it was before layout mode. */
export function undo() {
  if (before) {
    views.set(before.views);
    sizes.set(before.sizes);
    hiddenViews.set(before.hidden);
  }
  before = null;
  layoutMode.set(false);
}

/** What the focused block is: `right, 39 columns`. */
export function placeWords(v: ViewInfo): string {
  const r = region(v);
  return r === "below" ? `below, ${sizes().below} rows` : `${r}, ${sizes()[r]} columns`;
}

/** The keys of layout mode, bound while it is on. */
export function LayoutKeys() {
  const stop = keymap.bind(
    {
      left: () => move("left"),
      right: () => move("right"),
      down: () => move("below"),
      minus: () => resize(-1),
      "=": () => resize(1),
      "shift+=": () => resize(1),
      h: hide,
      tab: next,
      enter: done,
      escape: undo,
    },
    // The agent's terminal keeps the focus while it is hidden: these win over it.
    { when: "always" },
  );
  cleanup(stop);
  return null;
}

/** ` Layout   Changes: right, 39 columns      Left   Below   Narrower   Wider   Hide   Done` on the accent's tint (`.bg-ac`). */
export function LayoutBar() {
  const v = () => picked();
  const moves = () => (["left", "right", "below"] as Region[]).filter((r) => !v() || region(v()!) !== r);
  const word = (r: Region) => (r === "below" ? "Below" : r === "left" ? "Left" : "Right");
  return (
    <View style={{ height: CH, flexDirection: "row", width: cols() * CW, backgroundColor: C.bgAc }}>
      <Text style={{ color: C.ac }}> Layout   </Text>
      <Text style={{ color: C.ac, fontWeight: "700" }} numberOfLines={1}>
        {v() ? v()!.title : ""}
      </Text>
      <Text style={{ flexGrow: 1, color: C.ac }} numberOfLines={1}>
        {v() ? `: ${placeWords(v()!)}` : ""}
      </Text>
      <Each of={moves()}>
        {(r: () => Region) => (
          <View style={{ height: CH, flexDirection: "row" }}>
            <Button text={word(r())} onPress={() => move(r())} />
            <Gap />
          </View>
        )}
      </Each>
      <Button text="Narrower" onPress={() => resize(-1)} />
      <Gap />
      <Button text="Wider" onPress={() => resize(1)} />
      <Gap />
      <Button text="Hide" onPress={hide} />
      <Gap />
      <Button text="Done" kind="primary" onPress={done} />
      <Gap />
    </View>
  );
}

/** The outline inside a block in layout mode: dots where the view draws (`.dd`). */
export function Outline(p: { w: number; h: number }) {
  const line = `  ${"·".repeat(Math.max(0, p.w - 4))}`;
  return <Text style={{ color: C.dd }}>{Array(Math.max(0, p.h)).fill(line).join("\n")}</Text>;
}
