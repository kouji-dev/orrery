// An extension's pane (decision 0184, plan 63 step 2; board `design/desktop/desktop.dc.html#tabs-api`, "01b · The
// Files pane"): the shell draws its card, its header (the kind's icon, the title, a badge, the kind's actions, close)
// and the strip of its items (a file icon, the name, the unsaved dot, ✕); the host draws the extension's copy under
// them (its block, `shell.ts`). When the kind is not installed or the copy does not run, the shell says why there.
//
// Also the wire to the host: `panes` (every open extension pane, so the host keeps a copy of each), each copy's own
// `viewProps.__pane`, a view's `tabs` asks (`desktopCommands.tabs`), and `desk` in the `focus` post (`focusExtra.desk`).
//
// Limits: a middle press closes an item only where nsh reports the pressed button on `onPress`; the strip scrolls a
// whole item a wheel notch, never by points; `openPane`'s `side` is not honoured (a pane opens right of `of`).
import { effect, signal, untracked, Text, View } from "nsh";
import { Button, Empty, FileIcon, ICONS, Icon, IconButton, ds, palette, tip } from "@getorrery/app/ui";
import { post } from "app/orrery.js";
import { LOCAL, desktopCommands, say, screen } from "app/state.js";
import { focusExtra } from "app/panels.js";
import { WEB_PAGE, actionsOn, copiesOf, copyKey, deskOf, isExt, selfOf, type Facts, type Item, type PaneOpts } from "./arrange.js";
import { EDGE, ITEM_STRIP, PANE_HEAD, shownDesk } from "./shell.js";
import { headerDrag } from "./groups.js";
import { Note } from "./panes.js";
import { folderOf, folders, sessions } from "./sessions.js";
import { stateOf } from "./lifecycle.js";
import {
  closeExtItem,
  closeExtPane,
  deskTabs,
  extOff,
  focusPane,
  focusedPane,
  kindOf,
  kindsKnown,
  moveExtPane,
  openExtItem,
  openExtPane,
  openedProps,
  paneActions,
  paneHooks,
  setExtPane,
  showExtItem,
  shownFolder,
  shownTab,
  tabFolder,
  updateExtItem,
  type DeskTab,
  type Pane,
  type PaneAction,
} from "./tabs.js";

// ── Header buttons (decision 0184 §7) ───────────────────────────────────────────────────────────────────────

/**
 * An action's `run`, on behalf of its extension, routed as a view's `run` is, with `args` (an action's: the id of the
 * pane its button is on); a refusal is said.
 */
export function runAction(a: Pick<PaneAction, "ext" | "run" | "title">, args: string[] = []) {
  const tell = (r: { ok: boolean; error?: string; refused?: { why: string; fix: string } }) => r.ok || say(`✗ ${a.title}: ${r.refused ? `${r.refused.why}: ${r.refused.fix}` : r.error}`);
  if (!paneHooks.run) return say(`✗ ${a.title} did not run: the window is still starting, try again`);
  const now = paneHooks.run(a.ext, a.run, args, tell);
  if (now) tell(now);
}
/** The actions on `on` (`pane:terminal`, or a pane kind) whose `when` holds, as icon buttons; a press focuses `pane` and passes its id. */
export function Actions(p: { on: () => string; facts: () => Facts; pane: () => string }) {
  return (
    <>
      {actionsOn(paneActions(), p.on(), p.facts()).map((a) => (
        <IconButton icon={a.icon} size={24} title={a.title} label={a.title} onPress={() => (focusPane(p.pane()), runAction(a, [p.pane()]))} />
      ))}
    </>
  );
}
/**
 * A web page beside `of` (decision 0178; 0184 §9), at `address` when one is given: the Browser extension's command,
 * as its globe runs it. Without that extension it says how to get it.
 */
export function openWebPage(of: string | null, address = "") {
  if (untracked(kindsKnown) && !untracked(() => kindOf(WEB_PAGE))) return say("✗ No web pages here: install Browser on the Extensions screen, then try again");
  runAction({ ext: "browser", run: WEB_OPEN, title: "Open a web page" }, [of ?? "", address]);
}
/** The Browser extension's command that opens its pane (`harness/extensions/views/browser`). */
export const WEB_OPEN = "browser.open";
/** No session in an extension pane: only `always` holds. */
const NO_FACTS: Facts = { running: false, agent: false, repo: false };

// ── The pane ────────────────────────────────────────────────────────────────────────────────────────────────

/** A middle press (the pointer's wheel button). */
const middle = (e: any) => (e?.button ?? e?.nativeEvent?.button) === 1;

/** One item of the strip: its icon (a kit icon it names, else its title's file icon), its title, the unsaved dot, ✕. */
function ItemTab(p: { pane: () => Pane; item: () => Item }) {
  const on = () => p.pane().item === p.item().id;
  const close = () => void closeExtItem(p.pane().id, p.item().id);
  const icon = () => p.item().icon;
  return (
    <View
      // shortcut: nsh's `onPress` is assumed to carry the pressed button; a middle press does nothing where it does not.
      onPress={(e: any) => (middle(e) ? close() : (focusPane(p.pane().id), showExtItem(p.pane().id, p.item().id)))}
      accessibilityLabel={`${p.item().title}${p.item().dirty ? ", unsaved" : ""}`}
      tooltip={tip(p.item().id)}
      hoverStyle={on() ? undefined : { backgroundColor: ds.tabHover }}
      style={{ height: ITEM_STRIP - 1, maxWidth: 220, flexShrink: 0, flexDirection: "row", alignItems: "center", gap: 6, paddingLeft: 10, paddingRight: 2, borderRightWidth: 1, borderColor: ds.hair, backgroundColor: on() ? ds.bg : "transparent", cursor: "pointer" }}
    >
      {on() ? <View style={{ position: "absolute", left: 0, right: 0, top: 0, height: 2, backgroundColor: ds.ind }} /> : null}
      {icon() && icon()! in ICONS ? <Icon name={icon()!} size={14} tone="d" /> : <FileIcon name={p.item().title} size={14} />}
      <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12.5, color: on() ? palette.ink : palette.d }}>{p.item().title}</Text>
      {p.item().dirty ? <View accessibilityLabel="unsaved" style={{ width: 7, height: 7, borderRadius: 4, backgroundColor: palette.d2, flexShrink: 0 }} /> : null}
      <View
        tooltip={tip(p.item().dirty ? "Close · it asks first: unsaved changes" : "Close")}
        accessibilityLabel={`Close ${p.item().title}`}
        onPress={close}
        hoverStyle={{ backgroundColor: palette.chip, opacity: 1 }}
        style={{ width: 22, height: 22, borderRadius: 4, alignItems: "center", justifyContent: "center", opacity: on() ? 1 : 0.45, flexShrink: 0, cursor: "pointer" }}
      >
        <Icon name="close" size={10} tone="dd" />
      </View>
    </View>
  );
}

/** The strip of items (32 high), scrolled sideways a whole item a wheel notch; the shown one is kept in view from the left. */
function ItemStrip(p: { pane: () => Pane }) {
  const first = signal(0);
  const items = () => p.pane().items ?? [];
  effect(() => {
    const i = items().findIndex((x) => x.id === p.pane().item);
    if (i >= 0 && i < untracked(first)) first.set(i);
  });
  let wheel = 0;
  const onWheel = (e: any) => {
    const d = Math.abs(e?.delta?.x ?? 0) > Math.abs(e?.delta?.y ?? 0) ? e.delta.x : (e?.delta?.y ?? 0);
    wheel += e?.deltaMode === "lines" ? d : d / 40;
    const n = Math.trunc(wheel);
    wheel -= n;
    if (n) first.set(Math.max(0, Math.min(first() + n, items().length - 1)));
  };
  return (
    <View onWheel={onWheel} style={{ height: ITEM_STRIP, flexDirection: "row", alignItems: "center", backgroundColor: ds.panel, borderBottomWidth: 1, borderColor: ds.hair, overflow: "hidden", flexShrink: 0 }}>
      <Each of={items().slice(Math.min(first(), Math.max(0, items().length - 1)))} key={(x: Item) => x.id}>
        {(x: () => Item) => <ItemTab pane={p.pane} item={x} />}
      </Each>
    </View>
  );
}

/** The content's place when the copy draws nothing: its kind not installed, or why the copy does not run. */
function Off(p: { pane: () => Pane }) {
  const off = () => extOff(p.pane());
  const ext = () => p.pane().kind?.split(":")[0] ?? "";
  return (
    <>
      {off() === "missing" ? (
        <View style={{ flexGrow: 1, alignItems: "center", justifyContent: "center" }}>
          <Empty icon="extensions" text={`The ${ext()} extension is not installed.`} body="Install it on the Extensions screen: this pane opens again where it is." action={<Button text="Open Extensions" onPress={() => screen.set("extensions")} />} />
        </View>
      ) : off() ? (
        <Note view={() => (typeof off() === "object" ? (off() as any) : undefined)} />
      ) : null}
    </>
  );
}

/** An extension pane, filling the box the layout gives it (`paneRect`): its card, header, items, and its state. */
export function ExtPane(p: { pane: () => Pane; tab: () => DeskTab }) {
  const id = untracked(() => p.pane().id);
  const ring = () => (p.tab().panes.length > 1 && focusedPane() === id ? palette.pri : ds.hair);
  const kind = () => kindOf(p.pane().kind);
  return (
    <View onPress={() => focusPane(id)} style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0, flexDirection: "column", backgroundColor: ds.bg, borderRadius: 8, borderWidth: EDGE, borderColor: ring(), overflow: "hidden" }}>
      {/* Dragged by its header like a session's pane: onto the strip it leaves for a tab of its own. */}
      <View {...headerDrag(() => id)} focusable={false} style={{ height: PANE_HEAD, flexDirection: "row", alignItems: "center", gap: 6, paddingLeft: 10, paddingRight: 2, backgroundColor: ds.panel, borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
        <Icon name={p.pane().icon ?? kind()?.icon ?? "panel"} size={13} tone="d" />
        <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 13, fontWeight: "600", color: palette.ink }}>{p.pane().title || kind()?.title || p.pane().kind!}</Text>
        {p.pane().badge ? (
          <View style={{ minWidth: 16, height: 16, paddingHorizontal: 5, borderRadius: 8, backgroundColor: ds.hover, alignItems: "center", justifyContent: "center", flexShrink: 0 }}>
            <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d2 }}>{p.pane().badge!}</Text>
          </View>
        ) : null}
        <View style={{ flexGrow: 1 }} />
        <Actions on={() => p.pane().kind!} facts={() => NO_FACTS} pane={() => id} />
        <IconButton icon="close" size={24} title="Close pane" label="Close pane" onPress={() => void closeExtPane(id)} />
      </View>
      {p.pane().items ? <ItemStrip pane={p.pane} /> : null}
      <Off pane={p.pane} />
    </View>
  );
}

// ── The wire (plan 63's "The wire, fixed before building") ──────────────────────────────────────────────────

/** What a view reads as `desk` (decision 0184 §4), from what the shell holds now. */
const deskNow = () =>
  deskOf({
    lay: { tabs: deskTabs(), shown: shownTab(), focus: focusedPane() },
    folders: folders().map((f) => f.name),
    folderOf: Object.fromEntries(deskTabs().map((t) => [t.id, tabFolder(t)])),
    front: shownFolder(),
    sessions: sessions().map((s) => ({ name: s.name, dir: s.dir, machine: s.machine, folder: folderOf(s.name), running: stateOf(s.name) !== "stopped", agent: s.run ?? null })),
    local: LOCAL,
  });

const text = (v: unknown) => (typeof v === "string" && v ? v : undefined);
const record = (v: unknown) => (v && typeof v === "object" && !Array.isArray(v) ? (v as Record<string, unknown>) : undefined);
/** A view's item as the SDK sends it; its title defaults to the last part of its id (a path's file name). */
function itemOf(v: unknown): Item {
  const o = record(v);
  const id = text(o?.id);
  if (!id) throw new Error("an item needs an `id`: openItem(kind, { id, title })");
  return { id, title: text(o!.title) ?? (id.split(/[\\/]/).pop() || id), ...(text(o!.icon) ? { icon: text(o!.icon) } : {}), ...(o!.dirty === true ? { dirty: true } : {}), ...(record(o!.props) ? { props: record(o!.props) } : {}) };
}
/**
 * A view's `tabs` ask (the host checked that `kind` and `pane` are the caller's own): what it changes, answered `{ pane }`
 * for the two opens and `{}` for the rest; a mistake throws, answered `{ error }` with the fix.
 */
async function tabsAsked(what: string, args: unknown): Promise<unknown> {
  const a = record(args) ?? {};
  const where = a.where === "tab" || a.where === "beside" ? a.where : undefined;
  const once = a.once === "tab" || a.once === "folder" ? a.once : undefined;
  const opts: PaneOpts = { ...(where ? { where } : {}), ...(once ? { once } : {}), ...(text(a.of) ? { of: text(a.of) } : {}), ...(typeof a.state === "string" ? { state: a.state } : {}) };
  if (what === "openPane" || what === "openItem") {
    const kind = text(a.kind);
    if (!kind) throw new Error(`${what} needs a kind: "<ext>:<pane>", a [pane.<id>] of your orrery.toml`);
    return { pane: what === "openPane" ? openExtPane(kind, opts, record(a.props)) : openExtItem(kind, itemOf(a.item), opts) };
  }
  const id = text(a.pane);
  const pane = id ? untracked(deskTabs).flatMap((t) => t.panes).find((x) => x.id === id) : undefined;
  if (!pane) throw new Error(`no pane ${id ?? "(none given)"}: pass an id from panes() or from openPane`);
  const item = text(a.item);
  const hasItem = () => {
    if (!item || !pane.items?.some((x) => x.id === item)) throw new Error(`pane ${pane.id} has no item ${item ?? "(none given)"}: pass an id from its items`);
    return item;
  };
  switch (what) {
    case "closePane":
      // The host lets a view close only its own kind; any other pane would go as its ✕ does.
      if (!(await closeExtPane(pane.id))) throw new Error("the person kept it open: it has unsaved changes");
      return {};
    case "focusPane":
      focusPane(pane.id);
      return {};
    case "movePane": {
      const why = moveExtPane(pane.id, text(a.tab));
      if (why) throw new Error(why);
      return {};
    }
    case "closeItem":
      if (!(await closeExtItem(pane.id, hasItem()))) throw new Error("the person kept it open: it has unsaved changes");
      return {};
    case "showItem":
      showExtItem(pane.id, hasItem());
      return {};
    case "setPane": {
      const patch: { title?: string; icon?: string; badge?: string; state?: string } = {};
      for (const k of ["title", "icon", "badge", "state"] as const) if (typeof a[k] === "string") patch[k] = a[k] as string;
      setExtPane(pane.id, patch);
      return {};
    }
    case "updateItem": {
      const p = record(a.patch) ?? a;
      const patch: Partial<Omit<Item, "id">> = {};
      if (typeof p.title === "string") patch.title = p.title;
      if (typeof p.icon === "string") patch.icon = p.icon;
      if (typeof p.dirty === "boolean") patch.dirty = p.dirty;
      if (record(p.props)) patch.props = record(p.props);
      updateExtItem(pane.id, hasItem(), patch);
      return {};
    }
  }
  throw new Error(`\`${what}\` is not a tabs call: openPane, openItem, closePane, focusPane, movePane, closeItem, showItem, setPane or updateItem`);
}
/**
 * Starts, once: the `panes` post (the host keeps a copy of each open extension pane), each copy's `__pane`, the
 * `tabs` asks, and `desk` in the `focus` post.
 */
export function watchExtPanes() {
  let sent = "";
  effect(() => {
    const list = copiesOf(deskTabs());
    const json = JSON.stringify(list);
    if (json === sent) return;
    sent = json;
    post("panes", { panes: list });
  });
  // `viewProps` replaces what a copy was given: `openPane`'s props go with it each time. Sent only when it changed.
  const selves = new Map<string, string>();
  effect(() => {
    const front = shownDesk()?.id;
    const keys = new Set<string>();
    for (const t of deskTabs())
      for (const p of t.panes) {
        if (!isExt(p)) continue;
        const key = copyKey(p);
        keys.add(key);
        // Shown: in the tab in front, drawing (not missing, not stopped), no screen over the body.
        const props = { ...(openedProps.get(p.id) ?? {}), __pane: selfOf(p, t.id, t.id === front && !extOff(p) && !screen()) };
        const json = JSON.stringify(props);
        if (selves.get(key) === json) continue;
        selves.set(key, json);
        post("viewProps", { key, props });
      }
    for (const k of [...selves.keys()]) if (!keys.has(k)) selves.delete(k);
  });
  desktopCommands.tabs = (what, args) => tabsAsked(what, args);
  focusExtra.desk = deskNow;
}
