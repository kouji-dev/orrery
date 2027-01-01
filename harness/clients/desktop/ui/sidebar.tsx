// The sidebar's sections (decision 0191, board `#sidebar-sections` in `design/desktop/desktop.dc.html`): a view placed
// `sidebar.top` or `sidebar.bottom` is a header that folds it, then its own surface at its set height; the folders stay
// in the middle and fill the rest. The maths is `sidebardata.ts`'s; the host draws each view where `sidebarBlocks` says.
import { computed, signal, untracked, Text, View } from "nsh";
import { Icon, ds, focusRing, palette } from "@getorrery/app/ui";
import { call, explain } from "app/orrery.js";
import { hiddenViews, say, screen, views } from "app/state.js";
import { RAIL_HEAD, TOP, body, overlays, popupFrame, railFull, railFullW, type Block } from "./shell.js";
import { GROUP_HEAD, SECTION_HEAD, heights, places, type Ask } from "./sidebardata.js";
import { drawnFolders, foldersGrouped } from "./sessions.js";

/** The folder whose description is being typed in its row. */
export const describing = signal<string | null>(null);
/** A folder row's height: two lines in every row once one folder is described (or being), by the person or by their agent, so the list keeps one rhythm. */
export const rowH = computed(() => (drawnFolders().some((f) => f.description || f.written || f.name === describing()) ? 44 : 28));

/** `[layout] folded`: the sections shown as their header only; read once at start, written as one is folded. */
const folded = signal<string[]>([]);
let foldRead = false;
/** `[layout] folded` as the file has it now; also run when the file changes while open (`config-sync.ts`). */
export const syncFolded = () => call<{ layout?: { folded?: string[] } }>("about").then((a) => folded.set(a?.layout?.folded ?? []), () => undefined);
function readFolded() {
  if (foldRead) return;
  foldRead = true;
  void syncFolded();
}
function fold(key: string) {
  const next = untracked(folded).includes(key) ? untracked(folded).filter((k) => k !== key) : [...untracked(folded), key];
  folded.set(next);
  call("setting", { key: ["layout", "folded"], value: next.join(",") }).catch((e) =>
    say(`✗ The section's fold was not saved: ${explain(e)}. Set [layout] folded in config-ade.toml by hand.`),
  );
}

/** The sidebar's views in the layout's order (the host sorts them), with their content heights. None in icons only. */
const sections = computed(() => {
  if (!railFull()) return [];
  const list = views().filter((v) => (v.place === "sidebar.top" || v.place === "sidebar.bottom") && v.kind !== "json" && !hiddenViews().includes(v.key));
  const asks: Ask[] = list.map((v) => ({ key: v.key, at: v.place === "sidebar.top" ? "top" : "bottom", height: v.height, folded: folded().includes(v.key) }));
  // The folders keep their header, the list's 4 points of top padding and three rows.
  const hs = heights(body().h, asks, RAIL_HEAD + 4 + 3 * rowH() + (foldersGrouped() ? GROUP_HEAD : 0));
  return list.map((v, i) => ({ ...asks[i], title: v.title, h: hs[i] }));
});
type Section = ReturnType<typeof sections>[number];

/** Where the host draws each open section's view: nothing while a screen, a layer of the shell or the popup is over it. */
export const sidebarBlocks = computed<Block[]>(() => {
  if (screen() || overlays() > 0 || popupFrame()) return [];
  const s = sections();
  // The rail's column is its width less its 1-point right border.
  return places(TOP, body().h, railFullW() - 1, s, s.map((x) => x.h));
});

/** A section: its header (a press, Enter or Space folds it), then the room its view is drawn in. */
function SectionBox(p: { s: () => Section }) {
  const open = () => !p.s().folded;
  const toggle = () => fold(p.s().key);
  return (
    <View style={{ flexShrink: 0, ...(p.s().at === "top" ? { borderBottomWidth: 1 } : { borderTopWidth: 1 }), borderColor: ds.hair }}>
      <View
        focusable
        accessibilityLabel={`Section ${p.s().title}`}
        accessibilityState={{ expanded: open() }}
        onPress={toggle}
        onKeyDown={(event: any) => {
          const k = String((event?.nativeEvent ?? event)?.key ?? "");
          if (k === "Enter" || k === " ") toggle();
        }}
        hoverStyle={{ backgroundColor: palette.bar }}
        focusVisibleStyle={focusRing()}
        style={{ height: SECTION_HEAD, flexDirection: "row", alignItems: "center", gap: 6, paddingLeft: 8, paddingRight: 10, cursor: "pointer", flexShrink: 0 }}
      >
        <Icon name={open() ? "chevron-down" : "chevron-right"} size={12} tone="d" />
        <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 11, letterSpacing: 1.2, color: palette.d }}>{p.s().title.toUpperCase()}</Text>
      </View>
      <View style={{ height: p.s().h, flexShrink: 0 }} />
    </View>
  );
}

/** The sections at one end of the sidebar, stacked in the layout's order. */
export function Sections(p: { at: "top" | "bottom" }) {
  readFolded();
  return (
    <View style={{ flexShrink: 0 }}>
      <Each of={sections().filter((s) => s.at === p.at)} key={(s: Section) => s.key}>
        {(s: () => Section) => <SectionBox s={s} />}
      </Each>
    </View>
  );
}
