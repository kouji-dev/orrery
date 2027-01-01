// An extension's pane (decision 0184, plan 63 step 2; board `design/desktop/desktop.dc.html#tabs-api`, "01b · The
// Files pane"): the shell draws its card, its header (the kind's icon, the title, a badge, the kind's actions, close)
// and the strip of its items (a file icon, the name, the unsaved dot, ✕); the host draws the extension's copy under
// them (its block, `shell.ts`). A file another extension can show has a switch at the strip's end (decision 0212,
// `viewing.ts`): the strip is the shell's, so it answers whatever the viewer does. When the kind is not installed or the copy does not run, the shell says why there.
//
// Also the wire to the host: `panes` (every open extension pane, so the host keeps a copy of each), each copy's own
// `viewProps.__pane`, a view's `tabs` asks (`desktopCommands.tabs`), and `desk` and `own` (the session of each pane, view tab
// and dialog, decision 0219) in the `focus` post (`focusExtra`).
//
// Limits: a middle press closes an item only where nsh reports the pressed button on `onPress`; the strip scrolls a
// whole item a wheel notch, never by points; `openPane`'s `side` is not honoured (a pane opens right of `of`).
import { effect, signal, untracked, Text, View } from "nsh";
import { Button, Empty, FileIcon, ICONS, Icon, IconButton, Loading, Seg, deskTab, deskTabLine, ds, focusRing, palette, tip, fs } from "@getorrery/app/ui";
import { explain, post } from "app/orrery.js";
import { LOCAL, desktopCommands, popup as popupKey, refocus, say, screen, views } from "app/state.js";
import { focusExtra } from "app/panels.js";
import { popup } from "./bits.js";
import { WEB_PAGE, actionsOn, copiesOf, copyKey, deskOf, FILES_PANE, isExt, selfOf, type Facts, type Item, type Owner, type PaneOpts } from "./arrange.js";
import { EDGE, ITEM_STRIP, PANE_HEAD, paneRect, sessionTab, shownDesk } from "./shell.js";
import { headerDrag } from "./groups.js";
import { Note } from "./panes.js";
import { drawnFolders, folderOf, sessions } from "./sessions.js";
import { stateOf } from "./lifecycle.js";
import { TEXT, pathOf, viewerKey, viewersOf, wayLabel } from "./viewers.js";
import { drawKey, showAs, viewerOf, viewersFor, watchViewing } from "./viewing.js";
import {
  closeExtItem,
  closeExtPane,
  deskTabs,
  dialogOwner,
  liveTabs,
  extOff,
  focusPane,
  focusedPane,
  inPlace,
  itemed,
  kindOf,
  kindsKnown,
  moveExtPane,
  openExtItem,
  openExtPane,
  openedProps,
  ownerFor,
  paneActions,
  paneHooks,
  paneKinds,
  placeWith,
  runningTabs,
  setExtPane,
  showExtItem,
  shownFolder,
  shownTab,
  tabFolder,
  updateExtItem,
  watchDialog,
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
  const tell = (r: { ok: boolean; error?: string; refused?: { why: string; fix: string } }) => r.ok || say(`✗ ${a.title}: ${explain(r)}`);
  if (!paneHooks.run) return say(`✗ ${a.title} did not run: the window is still starting, try again`);
  const now = paneHooks.run(a.ext, a.run, args, tell);
  if (now) tell(now);
}
/** A pane's header or strip pressed: it is focused, and the press took the keys from its copy when it was already, so they go back. */
const pressPane = (id: string) => (focusPane(id), refocus.update((n) => n + 1));
/** The actions on `on` (`pane:terminal`, or a pane kind) whose `when` holds, as icon buttons; a press focuses `pane` and passes its id. */
export function Actions(p: { on: () => string; facts: () => Facts; pane: () => string }) {
  return (
    <>
      {actionsOn(paneActions(), p.on(), p.facts()).map((a) => (
        <IconButton icon={a.icon} size="sm" title={a.title} label={a.title} onPress={() => (pressPane(p.pane()), runAction(a, [p.pane()]))} />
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
  const close = () => (void closeExtItem(p.pane().id, p.item().id), refocus.update((n) => n + 1));
  const icon = () => p.item().icon;
  return (
    <View focusVisibleStyle={focusRing()}
      // shortcut: nsh's `onPress` is assumed to carry the pressed button; a middle press does nothing where it does not.
      onPress={(e: any) => (middle(e) ? close() : (pressPane(p.pane().id), showExtItem(p.pane().id, p.item().id)))}
      accessibilityLabel={`${p.item().title}${p.item().dirty ? ", unsaved" : ""}`}
      tooltip={tip(p.item().id)}
      hoverStyle={deskTab(on()).hoverStyle}
      style={{ ...deskTab(on()).style, height: ITEM_STRIP - 1, maxWidth: 220, flexShrink: 0, flexDirection: "row", alignItems: "center", gap: 6, paddingLeft: 10, paddingRight: 2, borderRightWidth: 1, borderColor: ds.hair, cursor: "pointer" }}
    >
      {on() ? deskTabLine() : null}
      {icon() && icon()! in ICONS ? <Icon name={icon()!} size={14} tone="d" /> : <FileIcon name={p.item().title} size={14} />}
      <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: fs.meta, color: on() ? palette.ink : palette.d }}>{p.item().title}</Text>
      {p.item().dirty ? <View accessibilityLabel="unsaved" style={{ width: 7, height: 7, borderRadius: 4, backgroundColor: palette.d2, flexShrink: 0 }} /> : null}
      <IconButton icon="close" size="sm" dim={!on()} title={p.item().dirty ? "Close · it asks first: unsaved changes" : "Close"} label={`Close ${p.item().title}`} onPress={close} />
    </View>
  );
}

/** Under this width the switch is icons. */
const NARROW_PANE = 360;

/**
 * How the file shown is drawn: the viewer that draws it (else the first by name) and Text; with two viewers or a
 * folder's own, ▾ lists them all. Nothing for a file only Files shows.
 */
function ViewerSwitch(p: { pane: () => Pane }) {
  const item = () => p.pane().items?.find((i) => i.id === p.pane().item);
  const all = () => (p.pane().kind === FILES_PANE && item() ? viewersOf(item()!, paneKinds()) : []);
  const now = () => viewerOf(p.pane()) ?? TEXT;
  const one = () => all().find((k) => k.kind === now()) ?? all()[0];
  const narrow = () => paneRect(p.pane().id).w < NARROW_PANE;
  const whole = () => wayLabel(one()!, true);
  const label = () => (narrow() ? whole() : wayLabel(one()!));
  const show = (way: string) => (pressPane(p.pane().id), showAs(p.pane(), item()!, way));
  const list = (e: any) =>
    popup(
      [
        ...all().map((k) => ({ id: k.kind, label: k.title, icon: k.icon ?? "panel", keys: k.workspace ? "this folder's" : k.ext, checked: k.kind === now() })),
        { id: TEXT, label: "Text", icon: "file", keys: "files", checked: now() === TEXT },
      ],
      show,
      e,
      { w: 24, h: 24 },
    );
  return (
    <>
      {all().length ? (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 2, flexShrink: 0, paddingHorizontal: 2 }}>
          <View tooltip={label() === whole() ? undefined : tip(whole())}>
            <Seg
              label={`Show ${item()!.title} as`}
              options={[
                { value: one()!.kind, label: label(), ...(narrow() ? { icon: one()!.icon ?? "panel" } : {}) },
                { value: TEXT, label: "Text", ...(narrow() ? { icon: "file" } : {}) },
              ]}
              value={now()}
              onChange={show}
            />
          </View>
          {all().length > 1 || all()[0].workspace ? <IconButton icon="chevron-down" size="sm" title="Other ways to show it" label={`Other ways to show ${item()!.title}`} onPress={list} /> : null}
        </View>
      ) : null}
    </>
  );
}

/** The strip of items (32 high), scrolled sideways a whole item a wheel notch; the shown one is kept in view from the left. The switch at its end never scrolls. */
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
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "row", alignItems: "center", overflow: "hidden" }}>
        <Each of={items().slice(Math.min(first(), Math.max(0, items().length - 1)))} key={(x: Item) => x.id}>
          {(x: () => Item) => <ItemTab pane={p.pane} item={x} />}
        </Each>
      </View>
      <ViewerSwitch pane={p.pane} />
    </View>
  );
}

/** The content's place when the copy draws nothing: its kind not installed, why the copy does not run, or a viewer on its way. */
function Off(p: { pane: () => Pane }) {
  const off = () => extOff(p.pane(), drawKey(p.pane()));
  const ext = () => p.pane().kind?.split(":")[0] ?? "";
  // The host lists a copy once it is made; its window then covers this.
  const opening = () => {
    const viewer = viewerOf(p.pane());
    const v = viewer && views().find((x) => x.key === viewerKey(viewer, p.pane().id));
    return viewer && (!v || v.state === "building") ? kindOf(viewer)?.title : undefined;
  };
  return (
    <>
      {off() === "missing" ? (
        <View style={{ flexGrow: 1, alignItems: "center", justifyContent: "center" }}>
          <Empty icon="extensions" text={`The ${ext()} extension is not installed.`} action={<Button text="Open Extensions" onPress={() => screen.set("extensions")} />} />
        </View>
      ) : off() ? (
        <Note view={() => (typeof off() === "object" ? (off() as any) : undefined)} />
      ) : opening() ? (
        <View style={{ paddingVertical: 6, paddingHorizontal: 14 }}>
          <Loading text={`Opening ${opening()}…`} rows={3} />
        </View>
      ) : null}
    </>
  );
}

/** An extension pane, filling the box the layout gives it (`paneRect`): its card, header, items, and its state. A place's page (decision 0215) has no card and no header. */
export function ExtPane(p: { pane: () => Pane; tab: () => DeskTab }) {
  const id = untracked(() => p.pane().id);
  const ring = () => (p.tab().panes.length > 1 && focusedPane() === id ? palette.pri : ds.hair);
  const kind = () => kindOf(p.pane().kind);
  // Read once: a pane never goes into a place or out of one.
  const bare = untracked(() => inPlace(p.tab()));
  return (
    <View onPress={() => pressPane(id)} style={{ position: "absolute", left: 0, top: 0, right: 0, bottom: 0, flexDirection: "column", backgroundColor: ds.bg, ...(bare ? {} : { borderRadius: 8, borderWidth: EDGE, borderColor: ring() }), overflow: "hidden" }}>
      {/* Dragged by its header like a session's pane: onto the strip it leaves for a tab of its own. */}
      {bare ? null : <View {...headerDrag(() => id)} focusable={false} style={{ height: PANE_HEAD, flexDirection: "row", alignItems: "center", gap: 6, paddingLeft: 10, paddingRight: 2, backgroundColor: ds.panel, borderBottomWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>
        <Icon name={p.pane().icon ?? kind()?.icon ?? "panel"} size={13} tone="d" />
        <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 13, fontWeight: "600", color: palette.ink }}>{p.pane().title || kind()?.title || p.pane().kind!}</Text>
        {p.pane().badge ? (
          <View style={{ minWidth: 16, height: 16, paddingHorizontal: 5, borderRadius: 8, backgroundColor: ds.hover, alignItems: "center", justifyContent: "center", flexShrink: 0 }}>
            <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d2 }}>{p.pane().badge!}</Text>
          </View>
        ) : null}
        <View style={{ flexGrow: 1 }} />
        <Actions on={() => p.pane().kind!} facts={() => NO_FACTS} pane={() => id} />
        <IconButton icon="close" size="sm" title="Close pane" label="Close pane" onPress={() => void closeExtPane(id)} />
      </View>}
      {itemed(p.pane()) ? <ItemStrip pane={p.pane} /> : null}
      <Off pane={p.pane} />
    </View>
  );
}

// ── The wire (plan 63's "The wire, fixed before building") ──────────────────────────────────────────────────

/** What a view reads as `desk` (decision 0184 §4), from what the shell holds now. */
const deskNow = () =>
  deskOf({
    lay: { tabs: liveTabs(), shown: shownTab(), focus: focusedPane() },
    folders: drawnFolders(),
    folderOf: Object.fromEntries(liveTabs().map((t) => [t.id, tabFolder(t)])),
    front: shownFolder(),
    sessions: sessions().map((s) => ({ id: s.id, name: s.name, dir: s.dir, machine: s.machine, folder: folderOf(s.name), running: stateOf(s.name) !== "stopped", agent: s.run ?? null })),
    local: LOCAL,
  });

/** The session of every copy, view tab and dialog that has its own, by its key: a tab, null for none, or that it is gone or not known. */
function ownNow() {
  const own: ReturnType<NonNullable<typeof focusExtra.own>> = {};
  const put = (key: string, o: Owner | undefined) => {
    const t = o?.session && !o.gone ? sessionTab(o.session) : undefined;
    own[key] = o && !o.session ? null : t && t.machine === o!.machine ? t : { gone: true, ...(o ? { session: o.session, machine: o.machine } : {}) };
  };
  const tabs = runningTabs();
  const owners = new Map(tabs.flatMap((t) => t.panes).map((p) => [p.id, p.owner]));
  for (const c of copiesOf(tabs, viewersFor, inPlace)) if (!c.place) put(c.key, owners.get(c.id));
  for (const t of liveTabs()) if (t.view) put(t.view.key, t.view.owner);
  if (popupKey() && dialogOwner()) put(popupKey()!, dialogOwner());
  return own;
}

const text = (v: unknown) => (typeof v === "string" && v ? v : undefined);
const record = (v: unknown) => (v && typeof v === "object" && !Array.isArray(v) ? (v as Record<string, unknown>) : undefined);
/** A view's item as the SDK sends it; its title defaults to the last part of its id (a path's file name). */
function itemOf(v: unknown): Item {
  const o = record(v);
  const id = text(o?.id);
  if (!id) throw new Error("an item needs an `id`: openItem(kind, { id, title })");
  return { id, title: text(o!.title) ?? (id.split(/[\\/]/).pop() || id), ...(text(o!.icon) ? { icon: text(o!.icon) } : {}), ...(o!.dirty === true ? { dirty: true } : {}), ...(record(o!.props) ? { props: record(o!.props) } : {}) };
}
/** What only the person does to a place's page (0215): each refusal says what to do instead. */
const notYours = (what: string) => new Error(`${what}: open a pane of your own with openPane`);
/**
 * A view's `tabs` ask (the host checked that `kind` and `pane` are the caller's own): what it changes, answered `{ pane }`
 * for the two opens, `{ folder, pane }` for `openFolder` and `{}` for the rest; a mistake throws, answered `{ error }` with the fix.
 */
async function tabsAsked(what: string, args: unknown): Promise<unknown> {
  const a = record(args) ?? {};
  const where = a.where === "tab" || a.where === "beside" ? a.where : undefined;
  const once = a.once === "tab" || a.once === "folder" ? a.once : undefined;
  const opts: PaneOpts = { ...(where ? { where } : {}), ...(once ? { once } : {}), ...(text(a.of) ? { of: text(a.of) } : {}), ...(typeof a.state === "string" ? { state: a.state } : {}) };
  // `from`: the host's word for the view that asks.
  if (what === "openPane" || what === "openItem") opts.owner = ownerFor(opts.of, text(a.from));
  if (what === "openPane" || what === "openItem") {
    const kind = text(a.kind);
    if (!kind) throw new Error(`${what} needs a kind: "<ext>:<pane>", a [pane.<id>] of your orrery.toml`);
    return { pane: what === "openPane" ? openExtPane(kind, opts, record(a.props)) : openExtItem(kind, itemOf(a.item), opts) };
  }
  if (what === "openFolder") {
    if (!paneHooks.openFolder) throw new Error("no folder made: the window is still starting, try again");
    return paneHooks.openFolder(a);
  }
  const id = text(a.pane);
  const pane = id ? untracked(liveTabs).flatMap((t) => t.panes).find((x) => x.id === id) : undefined;
  if (!pane) throw new Error(`no pane ${id ?? "(none given)"}: pass an id from panes() or from openPane`);
  const item = text(a.item);
  const hasItem = () => {
    if (!item || !pane.items?.some((x) => x.id === item)) throw new Error(`pane ${pane.id} has no item ${item ?? "(none given)"}: pass an id from its items`);
    return item;
  };
  // A folder's own page: a view reads it and names what is in it, and never moves, closes or fronts it.
  const place = placeWith(pane.id);
  const behind = place !== undefined && untracked(shownFolder) !== place;
  switch (what) {
    case "closePane":
      if (place !== undefined) throw new Error("a folder's own page is not closed: the person turns it off or deletes the folder");
      // The host lets a view close only its own kind; any other pane would go as its ✕ does.
      if (!(await closeExtPane(pane.id))) throw new Error("the person kept it open: it has unsaved changes");
      return {};
    case "focusPane":
      if (behind) throw notYours("only the person brings a folder's page to the front");
      focusPane(pane.id);
      return {};
    case "movePane": {
      if (place !== undefined) throw notYours("a folder's own page stays in its folder");
      if (untracked(deskTabs).some((t) => t.id === text(a.tab) && untracked(() => inPlace(t) || !liveTabs().includes(t)))) throw notYours("a folder an extension fills holds its own page alone");
      const why = moveExtPane(pane.id, text(a.tab));
      if (why) throw new Error(why);
      return {};
    }
    case "closeItem":
      if (!(await closeExtItem(pane.id, hasItem()))) throw new Error("the person kept it open: it has unsaved changes");
      return {};
    case "showItem": {
      const it = hasItem();
      if (behind) throw notYours("only the person brings a folder's page to the front");
      showExtItem(pane.id, it);
      return {};
    }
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
  throw new Error(`\`${what}\` is not a tabs call: openPane, openItem, openFolder, closePane, focusPane, movePane, closeItem, showItem, setPane or updateItem`);
}
/**
 * Starts, once, the `panes` post: the host keeps a copy of each extension pane (a place's from the first time it is shown
 * until its folder is closed). After `wire`, whose `focus` post says each pane's session: a copy asks as it loads.
 */
export function watchCopies() {
  let sent = "";
  effect(() => {
    const list = copiesOf(runningTabs(), viewersFor, inPlace);
    const json = JSON.stringify(list);
    if (json === sent) return;
    sent = json;
    post("panes", { panes: list });
  });
}
/** Starts, once: each copy's `__pane`, the `tabs` asks, and `desk` and `own` in the `focus` post. */
export function watchExtPanes() {
  // `viewProps` replaces what a copy was given: `openPane`'s props go with it each time. Sent only when it changed.
  const selves = new Map<string, string>();
  const send = (key: string, props: unknown) => {
    const json = JSON.stringify(props);
    if (selves.get(key) === json) return;
    selves.set(key, json);
    post("viewProps", { key, props });
  };
  /** The item each viewer's copy last showed: it keeps that file while another is in front. */
  const lastShown = new Map<string, string>();
  effect(() => {
    const front = shownDesk()?.id;
    const keys = new Set<string>();
    for (const t of runningTabs())
      for (const p of t.panes) {
        if (!isExt(p)) continue;
        const key = copyKey(p);
        keys.add(key);
        // Shown: in the tab in front, drawing (not missing, not stopped), no screen over the body.
        const viewer = viewerOf(p);
        const shown = t.id === front && !extOff(p, drawKey(p)) && !screen();
        send(key, { ...(openedProps.get(p.id) ?? {}), __pane: { ...selfOf(p, t.id, shown && !viewer), ...(viewer ? { drawnBy: viewer } : {}) } });
        // A viewer reads its file and what the pane holds by name: another item's props and the pane's state are Files'.
        for (const kind of viewersFor(p)) {
          const k = viewerKey(kind, p.id);
          keys.add(k);
          const mine = p.items!.filter((i) => viewerOf(p, i) === kind);
          const file = mine.find((i) => i.id === p.item) ?? mine.find((i) => i.id === lastShown.get(k)) ?? mine[0];
          lastShown.set(k, file.id);
          const { root, line, at } = file.props ?? {};
          send(k, { file: { path: pathOf(file), root, line, at }, __pane: { ...selfOf(p, t.id, shown && viewer === kind), state: null, items: p.items!.map(({ props: _, ...i }) => i) } });
        }
      }
    for (const k of [...selves.keys()]) if (!keys.has(k)) (selves.delete(k), lastShown.delete(k));
  });
  watchViewing();
  desktopCommands.tabs = (what, args) => tabsAsked(what, args);
  watchDialog();
  focusExtra.desk = deskNow;
  focusExtra.own = ownNow;
}
