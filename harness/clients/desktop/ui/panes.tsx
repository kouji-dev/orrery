// The bottom pane and the popup's frame: the shell draws the pane's tabs and the frames, the host draws the view
// inside (its block, `shell.ts`). A view that is not running says why in its place. A session's own panel is
// `session.tsx`'s.
import { cleanup, Text, untracked, View } from "nsh";
import { Button, Close, Icon, IconButton, Muted, Tab, Tabs, ds, keymap, palette, fs, radius } from "@getorrery/app/ui";
import { call, post } from "app/orrery.js";
import { current, hiddenViews, sizes, viewFocus, views, type ViewInfo } from "app/state.js";
import { showInPane, write } from "app/layout.js";
import { focusExtra } from "app/panels.js";
import { GRIP, H, PANE_HEAD, W, belowH, belowOpen, belowView, belowViews, branchOf, centre, dirOf, dragging, dropOn, fileLayout, overlay, popupFrame, popupSize, tabRows } from "./shell.js";
import { REGIONS, dropAt, draft, isChanges, order, place, rowsOf, shift, shortDir, type Lists, type Region, type Row } from "./arrange.js";
import { home, sessions } from "./sessions.js";
import { CommentsButton } from "./comments.js";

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

/** Opens the bottom pane on `key`; a view moved right is a button on the session's header (pressed, it opens). */
function reveal(r: Region, key: string) {
  if (r !== "below") return;
  belowOpen.set(true);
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

/** A pane's `more` menu, under its button: the shown view's moves, then each hidden view to show again. */
export function paneMenu(r: Region, key: string | undefined, row: string[], e?: any) {
  void loadFileLayout();
  const rows = rowsNow();
  const items: Entry[] = [];
  const acts: Record<string, () => void> = {};
  const add = (id: string, label: string, icon: string, act: () => void, disabled = false) => {
    items.push({ id, label, icon, disabled });
    acts[id] = act;
  };
  if (key) {
    const title = titleOf(key);
    // No left column on the desktop: `[layout] left` is not offered.
    for (const to of REGIONS) if (to !== r && to !== "left") add(`to-${to}`, `Move to the ${PANE_WORD[to]}`, to === "below" ? "panel" : "panel-right", () => moveView(key, to));
    items.push("sep");
    const left = shift(rows, key, -1, row);
    const right = shift(rows, key, 1, row);
    add("left", "Move tab left", "arrow-left", () => commit(left, `${title} moved left; saved to`), left === rows);
    add("right", "Move tab right", "arrow-right", () => commit(right, `${title} moved right; saved to`), right === rows);
    items.push("sep");
    add("hide", "Hide", "eye-off", () => commit(place(rowsNow(), key, "hidden"), `${title} hidden (a pane's menu shows it again); saved to`));
  }
  const hidden = rows.filter((x) => x.hidden && x.installed);
  if (hidden.length && items.length) items.push("sep");
  for (const h of hidden) add(`show:${h.key}`, `Show ${h.title}`, "eye", () => showOne(h.key));
  if (!items.length) add("none", "No view to move or show", "info", () => undefined, true);
  popup(items, (id) => acts[id]?.(), e, { w: 24, h: 24 });
}

/** The `more` button at the end of a pane's tab row. */
export const PaneMore = (p: { region: Region; shown: () => string | undefined; row: () => string[] }) => (
  <IconButton icon="more" size="sm" title="Move, reorder, hide or show views" onPress={(e?: any) => paneMenu(p.region, p.shown(), p.row(), e)} />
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
  // Esc cancels the drag, also from a terminal that kept the keys.
  const start = () => {
    const stops = [overlay(), keymap.bind({ escape: () => end(false) }, { when: "always" }), escCloses(() => end(false))];
    close = () => stops.forEach((s) => s());
  };
  return (
    <View
      onMoveShouldSetResponder={(_e: any, g: any) => Math.hypot(g.dx, g.dy) > 6}
      onResponderGrant={() => {
        dragging.set(p.view);
        start();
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
import { escCloses, popup, Splitter } from "./bits.js";
import { paneTabMenu, type Entry } from "./menus.js";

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

function PaneTabs(p: { region: "right" | "below"; list: () => ViewInfo[]; shown: () => ViewInfo | undefined; onClose: () => void }) {
  return (
    // 28 high (`--desk-pane-head-h`); a kit tab taller than the row is cut at its top, its line kept on the rule.
    <View style={{ height: PANE_HEAD, flexDirection: "row", alignItems: "flex-end", paddingHorizontal: 6, backgroundColor: dropTint(p.region), flexShrink: 0, overflow: "hidden" }}>
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
        <Tabs>
          {p.list().map((v) => (
            // Right-click: Hide this view (as layout mode's Hide), Reload.
            <DragTab region={p.region} view={v.key}>
            <View onContextMenu={(e: any) => popup(paneTabMenu({ view: v.key, ext: v.ext, title: v.title }), (id) => (id === "hide" ? hideView(v.key) : post("reload", { key: v.key })), e)}>
              <Tab
                title={v.title}
                on={p.shown()?.key === v.key}
                onPress={() => showInPane(p.region, v.key)}
              />
            </View>
            </DragTab>
          ))}
        </Tabs>
      </View>
      <View style={{ height: PANE_HEAD, flexDirection: "row", alignItems: "center", gap: 2 }}>
        <PaneMore region={p.region} shown={() => p.shown()?.key} row={() => p.list().map((v) => v.key)} />
        <IconButton icon="close" size="sm" title="Close" onPress={p.onClose} />
      </View>
    </View>
  );
}

/** The bottom pane, under the centre column only, while a view is placed `below`: its views' tabs, the shown one. */
export function BelowPane() {
  return (
    <View style={{ width: centre().w, height: belowH(), flexDirection: "column", backgroundColor: ds.panel, flexShrink: 0 }}>
      <View style={{ height: GRIP, borderTopWidth: 1, borderColor: ds.hair, flexShrink: 0 }} />
      <PaneTabs
        region="below"
        list={belowViews}
        shown={belowView}
        onClose={() => belowOpen.set(false)}
      />
      <Note view={belowView} />
    </View>
  );
}

/**
 * The popup's frame (decision 0160 §7) over the whole window, its backdrop dimming the rest: its title row here, the
 * view under it. `esc` or a press outside closes it. Changes is titled with its session, and says where.
 */
/** For Changes, the shown session's directory (`~` for home) and branch, apart; undefined for another view. */
const shownTerm = (v: ViewInfo) => {
  // As the views are told: a stopped session in front is not `current()`.
  const t = focusExtra.stopped?.() ?? current();
  return isChanges(v) && t && t.kind !== "view" ? t : undefined;
};
const popupTitle = (v: ViewInfo) => (shownTerm(v) ? `Changes · ${shownTerm(v)!.name}` : v.title);
const dirNow = (v: ViewInfo) => (shownTerm(v) ? shortDir(dirOf(shownTerm(v)!), home()) : undefined);
const branchNow = (v: ViewInfo) => (shownTerm(v) ? branchOf(shownTerm(v)!) : "");

export function PopupFrame(p: { onClose: () => void }) {
  const f = () => popupFrame()!;
  // Read once: a handle built again at each size it gives would lose the drag after its first move.
  const sizable = untracked(f).view.place !== "popup";
  cleanup(keymap.bind({ escape: p.onClose }, { when: "always" }));
  cleanup(escCloses(p.onClose));
  return (
    // The edges' handles are beside the scrim, not in it: a press on one must not close the dialog.
    <View style={{ position: "absolute", left: 0, top: 0, width: W(), height: H() }}>
    <View style={{ position: "absolute", left: 0, top: 0, width: W(), height: H(), backgroundColor: ds.scrim }} onPress={p.onClose}>
      <View onPress={() => undefined} focusable={false} style={{ position: "absolute", left: f().x, top: f().y, width: f().w, height: f().h, backgroundColor: ds.panel, borderWidth: 1, borderColor: ds.hair2, borderRadius: radius.xl, boxShadow: ds.shadow, overflow: "hidden" }}>
        {/* `.ss-dhdr`: 40 high, 14 in on the left, 8 on the right; its icon chip, the title 14, the directory in 12 mono,
            the branch as a pill, Esc, a 24-point ✕. */}
        <View style={{ height: 40, flexDirection: "row", alignItems: "center", gap: 8, paddingLeft: 14, paddingRight: 8, borderBottomWidth: 1, borderColor: ds.hair }}>
          <View style={{ width: 24, height: 24, borderRadius: radius.sm, backgroundColor: palette.sel, alignItems: "center", justifyContent: "center", flexShrink: 0 }}>
            <Icon name={isChanges(f().view) ? "commit" : "panel"} size={13} color={palette.ink} />
          </View>
          <Text style={{ numberOfLines: 1, flexShrink: 0, fontSize: fs.body, fontWeight: "600", color: palette.ink }}>{popupTitle(f().view)}</Text>
          <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, minWidth: 0, textAlign: "right", fontFamily: ds.mono, fontSize: fs.badge, color: palette.d }}>{dirNow(f().view) ?? ""}</Text>
          {branchNow(f().view) ? (
            <View style={{ height: 22, flexDirection: "row", alignItems: "center", gap: 5, paddingHorizontal: 8, borderRadius: radius.pill, borderWidth: 1, borderColor: ds.hair, flexShrink: 1, minWidth: 0, maxWidth: 260 }}>
              <Icon name="branch" size={12} tone="d" />
              <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontFamily: ds.mono, fontSize: fs.badge, color: palette.d2 }}>{branchNow(f().view)}</Text>
            </View>
          ) : null}
          {/* The dialog covers the header's own. */}
          {isChanges(f().view) ? <CommentsButton session={() => sessions().find((x) => x.name === shownTerm(f().view)?.name)?.id} /> : null}
          <Text style={{ fontFamily: ds.mono, fontSize: fs.tag, color: palette.d }}>Esc</Text>
          <IconButton icon="close" size="sm" title="Close" onPress={p.onClose} />
        </View>
      </View>
    </View>
      {/* Changes is dragged by its right and bottom edges; it stays centred, so an edge moved by d sizes it by 2d.
          Rounded: a Mac's pointer gives fractions of a point, and the host drops a block that is not whole points
          (`host.rs` `block`), which hid the dialog's view until a later move landed on a whole point. */}
      {!sizable ? null : <Splitter axis="x" style={() => ({ left: f().x + f().w, top: f().y, width: 6, height: f().h })} start={() => f().w / 2} move={(half) => popupSize.update((s) => ({ ...s, w: Math.round(half * 2) }))} />}
      {!sizable ? null : <Splitter axis="y" style={() => ({ left: f().x, top: f().y + f().h, width: f().w, height: 6 })} start={() => f().h / 2} move={(half) => popupSize.update((s) => ({ ...s, h: Math.round(half * 2) }))} />}
    </View>
  );
}
