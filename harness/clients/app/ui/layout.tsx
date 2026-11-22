// Layout mode (decision 0146 §2, design: layout): the person moves the views
// beside a tab; a view never places itself. The moves change a draft drawn
// at once; Done writes `[layout]` and `[layout.size]` to config-ade.toml (the
// host's `orrery.layout`), Esc puts everything back as it was.
import { cleanup, keymap, Text, View } from "nsh";
import { call, explain, post } from "./orrery.js";
import { CH, CW, cols, hiddenViews, label, layoutMode, layoutPick, mono, say, sizes, viewFocus, views, type ViewInfo } from "./state.js";
import { shown } from "./geometry.js";

type Region = "left" | "right" | "below";
const PLACE: Record<Region, ViewInfo["place"]> = { left: "pane.left", right: "pane.right", below: "below" };
const accent = mono ? undefined : "#58a6ff";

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
function save(said: string) {
  const placed = views().filter((v) => v.place !== "tab");
  const draft = {
    right: placed.filter((v) => region(v) === "right").map((v) => v.key),
    left: placed.filter((v) => region(v) === "left").map((v) => v.key),
    below: placed.filter((v) => region(v) === "below").map((v) => v.key),
    size: sizes(),
    hidden: hiddenViews(),
  };
  call<{ file: string }>("layout", draft).then(
    (r) => say(`✓ ${said} ${r?.file ?? "config-ade.toml"}`),
    (e) => say(`✗ ${explain(e)}`),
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

/** ` Layout   Changes: right, 39 columns      Left   Below   Narrower   Wider   Hide   Done`. */
export function LayoutBar() {
  const v = () => picked();
  const moves = () => (["left", "right", "below"] as Region[]).filter((r) => !v() || region(v()!) !== r);
  const word = (r: Region) => (r === "below" ? "Below" : r === "left" ? "Left" : "Right");
  return (
    <View style={{ height: CH, flexDirection: "row", width: cols() * CW }}>
      <Text style={{ flexGrow: 1, fontWeight: "700" }} numberOfLines={1}>
        {v() ? ` Layout   ${v()!.title}: ${placeWords(v()!)}` : " Layout"}
      </Text>
      <Each of={moves()}>
        {(r: () => Region) => (
          <Text onPress={() => move(r())} style={{ color: accent }}>
            {label(word(r()))}
            {"   "}
          </Text>
        )}
      </Each>
      <Text onPress={() => resize(-1)} style={{ color: accent }}>{label("Narrower")}   </Text>
      <Text onPress={() => resize(1)} style={{ color: accent }}>{label("Wider")}   </Text>
      <Text onPress={hide} style={{ color: accent }}>{label("Hide")}   </Text>
      <Text onPress={done} style={{ fontWeight: "700" }}>{label("Done")}  </Text>
    </View>
  );
}

/** The outline inside a block in layout mode: dots where the view draws. */
export function Outline(p: { w: number; h: number }) {
  const line = ` ${"·".repeat(Math.max(0, p.w - 2))}`;
  return <Text style={{ color: mono ? undefined : "#8b949e" }}>{Array(Math.max(0, p.h)).fill(line).join("\n")}</Text>;
}

