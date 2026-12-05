// The side and bottom panes and the popup's frame: the shell draws each pane's tabs and frame, the host draws
// the view inside (its block, `shell.ts`). A view that is not running says why in its place.
import { Text, View } from "nsh";
import { Menu, type MenuItem } from "nsh/desktop";
import { Button, Close, IconButton, Muted, Tab, Tabs, ds, palette } from "@getorrery/app/ui";
import { call, post } from "app/orrery.js";
import { hiddenViews, sizes, viewFocus, views, type ViewInfo } from "app/state.js";
import { showInPane, write } from "app/layout.js";
import { GRIP, PANE_HEAD, belowH, belowOpen, belowView, belowViews, body, centre, dockTerminals, dragging, dropOn, fileLayout, overlay, popupFrame, railOpen, railTab, rightView, rightViews, rightW, sideOpen, tabRows, terminalsShown } from "./shell.js";
import { DockShells } from "./terminals.js";
import { REGIONS, dropAt, draft, order, place, rowsOf, shift, type Lists, type Region, type Row } from "./arrange.js";

// ── Moving the views (the keys `[layout]` has, written as the terminal's layout mode writes them) ─────────────

const PANE_WORD: Record<Region, string> = { left: "left", right: "right", below: "bottom" };
const titleOf = (key: string) => views().find((v) => v.key === key)?.title ?? key;

/** `[layout]` as the file has it, for the views it names that are not installed; nothing when the host does not say. */
export const loadFileLayout = () => call<{ layout?: Lists }>("about").then((r) => fileLayout.set(r?.layout ?? {}), () => undefined);

/** Every pane view as a row of the draft, as the screen is now. */
export const rowsNow = () => rowsOf(views(), hiddenViews(), fileLayout());

/** Lays the views out as `next` says, at once, then writes it; a refusal puts the screen back as it was. */
export function commit(next: Row[], said: string) {
  const was = { views: views(), hidden: hiddenViews() };
  const d = draft(next, hiddenViews());
  views.set(order(views(), next));
  hiddenViews.set(d.hidden);
  const focus = viewFocus();
  if (focus && d.hidden.includes(focus)) {
    viewFocus.set(null);
    post("viewFocus", { key: null });
  }
  write({ ...d, size: sizes() }, said, () => {
    views.set(was.views);
    hiddenViews.set(was.hidden);
  });
}

/** Opens `r`'s pane on `key`. */
function reveal(r: Region, key: string) {
  if (r === "left") {
    railOpen.set(true);
    railTab.set(key);
    return;
  }
  if (r === "right") sideOpen.set(true);
  else {
    belowOpen.set(true);
    dockTerminals.set(false);
  }
  showInPane(r, key);
}

export function moveView(key: string, to: Region) {
  commit(place(rowsNow(), key, to), `${titleOf(key)} moved to the ${PANE_WORD[to]} pane; saved to`);
  reveal(to, key);
}
export function showOne(key: string) {
  const r = rowsNow().find((x) => x.key === key);
  if (!r) return;
  commit(place(rowsNow(), key, r.region), `${r.title} shown again; saved to`);
  reveal(r.region, key);
}

/** A pane's `more` menu: the shown view's moves, then each hidden view to show again. Drawn by the system, over the views. */
export function paneMenu(r: Region, key: string | undefined, row: string[]) {
  void loadFileLayout();
  const rows = rowsNow();
  const items: MenuItem[] = [];
  if (key) {
    const title = titleOf(key);
    for (const to of REGIONS) if (to !== r) items.push({ label: `Move to the ${PANE_WORD[to]}`, onSelect: () => moveView(key, to) });
    items.push({ type: "separator" });
    const left = shift(rows, key, -1, row);
    const right = shift(rows, key, 1, row);
    items.push({ label: "Move tab left", disabled: left === rows, onSelect: () => commit(left, `${title} moved left; saved to`) });
    items.push({ label: "Move tab right", disabled: right === rows, onSelect: () => commit(right, `${title} moved right; saved to`) });
    items.push({ type: "separator" });
    items.push({ label: "Hide", onSelect: () => commit(place(rowsNow(), key, "hidden"), `${title} hidden (a pane's menu shows it again); saved to`) });
  }
  const hidden = rows.filter((x) => x.hidden && x.installed);
  if (hidden.length && items.length) items.push({ type: "separator" });
  for (const h of hidden) items.push({ label: `Show ${h.title}`, onSelect: () => showOne(h.key) });
  if (!items.length) items.push({ label: "No view to move or show", disabled: true });
  void Menu.popup(items);
}

/** The `more` button at the end of a pane's tab row. */
export const PaneMore = (p: { region: Region; shown: () => string | undefined; row: () => string[] }) => (
  <IconButton icon="more" size={24} title="Move, reorder, hide or show views" onPress={() => paneMenu(p.region, p.shown(), p.row())} />
);

/**
 * A tab that drags (past 6 points) onto another pane's tab row. While it drags the views leave the screen, so the
 * pointer stays over the shell's own points the whole way.
 */
export function DragTab(p: { region: Region; view: string; children: any }) {
  let close: (() => void) | null = null;
  const end = (drop: boolean) => {
    const to = dropOn();
    dragging.set(null);
    dropOn.set(null);
    close?.();
    close = null;
    if (drop && to && to !== p.region) moveView(p.view, to);
  };
  return (
    <View
      onMoveShouldSetResponder={(_e: any, g: any) => Math.hypot(g.dx, g.dy) > 6}
      onResponderGrant={() => {
        dragging.set(p.view);
        close = overlay();
      }}
      // A move brings its event only: the pointer's place in the window is on it.
      onResponderMove={(e: any) => dropOn.set(dropAt(tabRows(), Number(e?.pageX ?? e?.nativeEvent?.pageX ?? 0), Number(e?.pageY ?? e?.nativeEvent?.pageY ?? 0)))}
      onResponderRelease={() => end(true)}
      onResponderTerminate={() => end(false)}
      style={{ opacity: dragging() === p.view ? 0.45 : 1 }}
    >
      {p.children}
    </View>
  );
}

/** A tab row's tint while a tab drags: a target, and stronger under the pointer. */
export const dropTint = (r: Region) => (dragging() ? (dropOn() === r ? palette.pri + "40" : palette.pri + "14") : ds.panel);
import { hideView } from "app/layout.js";
import { popup } from "./bits.js";
import { paneTabMenu } from "./menus.js";

/** What a view's block says while it does not run (as the terminal's block frame): why, and the fix. */
/** Why a view draws nothing (stopped, refused, asking for more), with what to do; nothing while it runs. */
export function Note(p: { view: () => ViewInfo | undefined }) {
  const v = p.view;
  const state = () => v()?.state ?? "ready";
  if (state() === "ready" || state() === "stale" || state() === "building") return null;
  const why = () => (state() === "consent" ? "It asks for more than you allowed." : String(v()?.detail?.why ?? v()?.detail ?? state()));
  const fix = () => (state() === "consent" ? "Open Add-ons to allow it." : String(v()?.detail?.fix ?? "Reload it."));
  return (
    <View style={{ padding: 14, gap: 8 }}>
      <Text style={{ color: palette.er }}>{`✗ ${v()?.title}: ${why()}`}</Text>
      <Muted>{fix()}</Muted>
      <Button text="Reload" onPress={() => post("reload", { key: v()?.key })} />
    </View>
  );
}

function PaneTabs(p: { region: "right" | "below"; list: () => ViewInfo[]; shown: () => ViewInfo | undefined; onClose: () => void; extra?: any }) {
  return (
    <View style={{ height: PANE_HEAD, flexDirection: "row", alignItems: "flex-end", paddingHorizontal: 6, backgroundColor: dropTint(p.region), flexShrink: 0 }}>
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
        <Tabs>
          {p.list().map((v) => (
            // Right-click: Hide this view (as layout mode's Hide), Reload.
            <DragTab region={p.region} view={v.key}>
            <View onContextMenu={(e: any) => popup(paneTabMenu(), (id) => (id === "hide" ? hideView(v.key) : post("reload", { key: v.key })), e)}>
              <Tab
                title={v.title}
                on={p.shown()?.key === v.key}
                onPress={() => {
                  if (p.region === "below") dockTerminals.set(false);
                  showInPane(p.region, v.key);
                }}
              />
            </View>
            </DragTab>
          ))}
          {p.extra}
        </Tabs>
      </View>
      <View style={{ height: PANE_HEAD, flexDirection: "row", alignItems: "center", gap: 2 }}>
        <PaneMore region={p.region} shown={() => p.shown()?.key} row={() => p.list().map((v) => v.key)} />
        <Close onPress={p.onClose} />
      </View>
    </View>
  );
}

/** The side pane, the body's full height: its splitter's band (a rule, then the panel), its tabs, its view. */
export function SidePane() {
  return (
    <View style={{ width: rightW(), height: body().h, flexDirection: "row", backgroundColor: ds.panel, flexShrink: 0 }}>
      <View style={{ width: GRIP, borderLeftWidth: 1, borderColor: ds.hair, flexShrink: 0 }} />
      <View style={{ width: rightW() - GRIP, flexDirection: "column" }}>
        <PaneTabs region="right" list={rightViews} shown={rightView} onClose={() => sideOpen.set(false)} />
        <Note view={rightView} />
      </View>
    </View>
  );
}

/** The bottom dock, under the centre column only: its views' tabs, then Terminal (the plain terminals). */
export function BelowPane(p: { run: (command: string) => void }) {
  return (
    <View style={{ width: centre().w, height: belowH(), flexDirection: "column", backgroundColor: ds.panel, flexShrink: 0 }}>
      <View style={{ height: GRIP, borderTopWidth: 1, borderColor: ds.hair, flexShrink: 0 }} />
      <PaneTabs
        region="below"
        list={belowViews}
        shown={belowView}
        onClose={() => belowOpen.set(false)}
        extra={<Tab title="Terminal" glyph="terminal" on={terminalsShown()} onPress={() => (terminalsShown() ? undefined : p.run("terminal"))} />}
      />
      {terminalsShown() ? <DockShells /> : <Note view={belowView} />}
    </View>
  );
}

/** The popup's frame (decision 0160 §7): its title row here, the view under it. `esc` or a press outside closes it. */
export function PopupFrame(p: { onClose: () => void }) {
  const f = () => popupFrame()!;
  return (
    <View style={{ position: "absolute", left: 0, top: body().y, width: body().w, height: body().h, backgroundColor: ds.scrimPane }} onPress={p.onClose}>
      <View style={{ position: "absolute", left: f().x, top: f().y - body().y, width: f().w, height: f().h, backgroundColor: ds.panel, borderWidth: 1, borderColor: ds.hair2, borderRadius: 8 }}>
        <View style={{ height: 40, flexDirection: "row", alignItems: "center", paddingHorizontal: 12, borderBottomWidth: 1, borderColor: ds.hair }}>
          <Text style={{ flexGrow: 1, fontWeight: "600", color: palette.ink }}>{f().view.title}</Text>
          <Close onPress={p.onClose} />
        </View>
      </View>
    </View>
  );
}
