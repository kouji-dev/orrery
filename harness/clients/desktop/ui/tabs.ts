// What is open (decision 0167, plan 61): the top bar's tabs, each one pane or a group of two or three in a row or a
// column, each pane a session by its NAME; an extension's pane; a view's tab. Knows nothing of terminals' lifetime: `openSession` asks
// `lifecycle.ts` to start a stopped one, and nothing else crosses. The moves are pure, in `arrange.ts`.
// `[[tabs]]` of config-ade.toml holds them (host `orrery.tabs` / `orrery.tabsSave`): read at start, written as they change.
import { batch, effect, signal, untracked } from "nsh";
import { call, explain, on } from "app/orrery.js";
import { say, views, type ViewInfo } from "app/state.js";
import { confirm, start, stateOf } from "./lifecycle.js";
import { pinnedFirst, pinnedStays } from "./pins.js";
import { folderOf, folders, load, loaded, sessions, setFolderOpen, setFolderPinned } from "./sessions.js";
import { held, saveRefusal } from "./trouble.js";
import { unsavedIn, viewOnSession } from "./unsaved.js";
import {
  closeItemIn,
  findPanesIn,
  movePaneIn,
  openItemIn,
  openPaneIn,
  paneKind,
  setPaneIn,
  showItemIn,
  updateItemIn,
  type Item,
  type Pane,
  type PaneOpts,
  besideIn,
  closeOthersIn,
  closePaneIn,
  closeRightIn,
  closeTabIn,
  dropIn,
  followIn,
  fromSaved,
  openIn,
  renameIn,
  reorderIn,
  rereadIn,
  splitIn,
  swapIn,
  tabWith,
  toNewTabIn,
  toSaved,
  viewIn,
  whereIn,
  type DeskTab,
  type Edge,
  type Lay,
  type SavedTab,
} from "./arrange.js";

export type { DeskTab, Pane } from "./arrange.js";
export { tabName } from "./arrange.js";

export const deskTabs = signal<DeskTab[]>([]);
/** A tab's id. */
export const shownTab = signal<string | null>(null);
/** A pane's id: the one with the keys (a press in it). */
export const focusedPane = signal<string | null>(null);
/** Split pressed with no session given: the pane and the way; the pane's switcher asks which session. */
export const splitAsk = signal<{ pane: string; dir: "row" | "column" } | null>(null);

let n = 0;
const fresh = () => `d${++n}`;
const now = (): Lay => untracked(() => ({ tabs: deskTabs(), shown: shownTab(), focus: focusedPane() }));

// ── Folders (decision 0179): the top bar's tabs are the open folders; a folder's tabs are the ones under it ──────

/** The folder in front when it shows no tab (none open in it). */
const frontFolder = signal<string | null>(null);
/** Per folder, the tab it last showed. */
const lastIn = signal<Record<string, string>>({});
/** The folder a tab is under: its own, else its first session's. */
export function tabFolder(t: DeskTab): string {
  const all = folders();
  if (t.folder && all.some((f) => f.name === t.folder)) return t.folder;
  // Only a terminal's session names a folder: an extension pane's `pane:<id>` (a web page's too) is none.
  const s = t.panes.find((p) => paneKind(p) === "terminal")?.session;
  return s ? folderOf(s) : (all[0]?.name ?? "");
}
/** The folders with a tab in the top bar, as it draws them: the pinned ones first, each group in the sidebar's order. */
export const openFolders = () => pinnedFirst(folders().filter((f) => f.open)).map((f) => f.name);
const isPinned = (name: string) => untracked(folders).some((f) => f.name === name && f.pinned);
/** The folder in front: the shown tab's, else the one last picked, else the first open one. */
export function shownFolder(): string | null {
  const t = deskTabs().find((x) => x.id === shownTab());
  if (t) return tabFolder(t);
  const open = openFolders();
  const f = frontFolder();
  return f !== null && open.includes(f) ? f : (open[0] ?? null);
}
/** The tabs under `folder`, in their order. */
export const folderTabs = (folder: string | null) => (folder === null ? [] : deskTabs().filter((t) => tabFolder(t) === folder));

/** Sets what a move answers; a string is why it cannot be done, said. */
function apply(next: Lay | string) {
  if (typeof next === "string") return say(next);
  const was = now();
  const here = untracked(shownFolder);
  // A tab that names no folder (a view's, or extension panes alone, a web page's among them) stays under the one it was in (its
  // session may have left it); a new one goes under the one in front, and keeps it (`folder` set).
  const named = (t: DeskTab) => t.folder || t.panes.some((p) => paneKind(p) === "terminal");
  const home = (t: DeskTab) => {
    const old = was.tabs.find((x) => x.id === t.id);
    return old ? untracked(() => tabFolder(old)) : here;
  };
  let tabs = next.tabs.map((t) => {
    const f = named(t) ? null : home(t);
    return f ? { ...t, folder: f } : t;
  });
  let { shown, focus } = next;
  untracked(() => {
    // The shown tab closed: the folder stays in front, on the tab it showed before or on none. Never a jump to another folder.
    const front = tabs.find((t) => t.id === shown);
    if (here !== null && was.shown !== null && was.shown !== shown && !tabs.some((t) => t.id === was.shown) && (!front || tabFolder(front) !== here)) {
      const mine = tabs.filter((t) => tabFolder(t) === here);
      const t = mine.find((x) => x.id === lastIn()[here]) ?? mine[0];
      shown = t?.id ?? null;
      focus = t?.panes[0]?.id ?? null;
    }
  });
  batch(() => {
    deskTabs.set(tabs);
    shownTab.set(shown);
    focusedPane.set(focus);
    untracked(() => {
      const t = tabs.find((x) => x.id === shown);
      const f = t ? tabFolder(t) : here;
      if (f === null) return;
      frontFolder.set(f);
      if (t && lastIn()[f] !== t.id) lastIn.set({ ...lastIn(), [f]: t.id });
      // A session opened in a closed folder opens the folder.
      if (t && folders().some((x) => x.name === f && !x.open)) void setFolderOpen(f, true).catch(() => undefined);
    });
  });
}
/** A folder in front (opened in the top bar when it was closed), on the tab it last showed. */
export function showFolder(name: string) {
  if (untracked(folders).some((f) => f.name === name && !f.open)) void setFolderOpen(name, true).catch((e) => say(`✗ ${explain(e)}`));
  const l = now();
  const mine = untracked(() => l.tabs.filter((t) => tabFolder(t) === name));
  const t = mine.find((x) => x.id === untracked(lastIn)[name]) ?? mine[0];
  frontFolder.set(name);
  if (t) showTab(t.id);
  else
    batch(() => {
      shownTab.set(null);
      focusedPane.set(null);
    });
}
/** A folder's tab closed in the top bar: the folder, its sessions and its tabs stay; the sidebar opens it again. */
export function closeFolder(name: string) {
  // A pinned folder stays: said before anything moves (the host refuses it too).
  if (isPinned(name)) return say(`✗ ${pinnedStays(name)}`);
  const open = untracked(openFolders);
  const at = open.indexOf(name);
  const front = untracked(shownFolder) === name;
  void setFolderOpen(name, false).catch((e) => say(`✗ ${explain(e)}`));
  if (!front) return;
  const rest = open.filter((f) => f !== name);
  const next = rest[Math.min(at, rest.length - 1)];
  if (next !== undefined) return showFolder(next);
  batch(() => {
    frontFolder.set(null);
    shownTab.set(null);
    focusedPane.set(null);
  });
}
/**
 * Pins or unpins a folder, and says so. Nothing moves before the host's answer: one move, and none on a refusal. The
 * folder in front stays in front. Resolves whether it was done.
 */
export function pinFolder(name: string, pinned: boolean): Promise<boolean> {
  const no = saveRefusal();
  if (no) return (say(`✗ ${name} is ${pinned ? "not pinned" : "still pinned"}: ${no}`), Promise.resolve(false));
  // The window cannot change a repository's list of folders (its menu has Pin off; this is `pin-folder`'s way here).
  if (pinned && untracked(folders).some((f) => f.name === name && f.workspace))
    return (say(`✗ ${name} is set by this repository's config-ade.toml, so it is not pinned: pin a folder of your own, or move its [[folders]] rows to your config-ade.toml.`), Promise.resolve(false));
  // Held by name: with no tab shown and none picked, the front is the bar's first folder, which a pin changes.
  const front = untracked(shownFolder);
  if (front !== null) frontFolder.set(front);
  return setFolderPinned(name, pinned).then(
    () => (say(pinned ? `✓ ${name} is pinned: it stays open, first in the top bar` : `✓ ${name} is unpinned`), true),
    (e) => (say(`✗ ${explain(e)}`), false),
  );
}
/** `pin-folder`: pins the folder in front, or unpins it. */
export function togglePin() {
  const f = untracked(shownFolder);
  if (f === null) return say("✗ No folder is in front: press one in the sidebar, then try again.");
  void pinFolder(f, !isPinned(f));
}
/** The next (1) or previous (-1) open folder, around the ends. */
export function cycleFolder(by: 1 | -1) {
  const open = untracked(openFolders);
  if (!open.length) return;
  const i = open.indexOf(untracked(shownFolder) ?? "");
  showFolder(open[(i + by + open.length) % open.length]);
}

/** Tracked on the tabs: what draws from it follows them. */
export const whereOpen = (session: string) => whereIn({ tabs: deskTabs(), shown: null, focus: null }, session);
/** Its own new tab, or the tab that has it, in front with the keys; a stopped session stays stopped, with its Start. */
export const showSession = (session: string) => apply(openIn(now(), session, fresh));
/** Its own new tab (started when it is stopped), or shows the tab that has it. */
export function openSession(session: string): void {
  showSession(session);
  if (untracked(() => stateOf(session)) === "stopped") void start(session);
}
/**
 * Its own new tab behind the one in front (`orrery.session.open`): one move, so the shown tab and the pane with the
 * keys never change, not even for a frame. One that has a tab is left where it is. Only when no tab shows does the new
 * one show. Starts nothing.
 */
export function openBehind(session: string): void {
  const l = now();
  if (whereIn(l, session)) return;
  const next = openIn(l, session, fresh);
  apply(l.shown === null ? next : { ...next, shown: l.shown, focus: l.focus });
}
/** A pane beside the focused one (three at most). */
export const openBeside = (session: string) => apply(besideIn(now(), session, fresh));
/** No session: the pane's switcher asks for one (`splitAsk`). */
export function splitPane(pane: string, dir: "row" | "column", session?: string): void {
  if (session === undefined) return splitAsk.set({ pane, dir });
  splitAsk.set(null);
  apply(splitIn(now(), pane, dir, session, fresh));
}
/** Swaps with the pane that shows it elsewhere. */
export const swapPane = (pane: string, session: string) => apply(swapIn(now(), pane, session));
/** Never stops the session. */
export const closePane = (pane: string) => apply(closePaneIn(now(), pane));
/** A move that drops tabs: the unsaved items of the panes it drops ask first (as a pane's ✕ does). Resolves whether it went. */
const dropping = (next: Lay | string) => askDiscard(unsavedIn(now(), next), () => apply(next));
export const closeTab = (tab: string) => dropping(closeTabIn(now(), tab));
export const closeOthers = (tab: string) => dropping(closeOthersIn(now(), tab));
export const closeRight = (tab: string) => dropping(closeRightIn(now(), tab));
/** Quitting: every open pane's unsaved items ask first; `go` runs once answered yes (at once when none). */
export const askBeforeQuit = (go: () => void) => void askDiscard(unsavedIn(now(), { tabs: [], shown: null, focus: null }), go);
export const paneToNewTab = (pane: string) => apply(toNewTabIn(now(), pane, fresh));
export const dropOnPane = (what: { tab: string } | { session: string }, pane: string, edge: Edge) => apply(dropIn(now(), what, pane, edge, fresh));
export const renameTab = (tab: string, name: string) => apply(renameIn(now(), tab, name));
/** The tab strip's drag: `tab` before `before` (null: last). */
export const moveTab = (tab: string, before: string | null) => apply(reorderIn(now(), tab, before));
/** A tab shown, its first pane (or the one it had) with the keys. */
export function showTab(tab: string) {
  const l = now();
  const t = l.tabs.find((x) => x.id === tab);
  if (!t) return;
  apply({ ...l, shown: tab, focus: tabWith(l, l.focus)?.id === tab ? l.focus : (t.panes[0]?.id ?? null) });
}
/** A pane pressed: it has the keys, its tab in front. */
export function focusPane(pane: string) {
  const l = now();
  const t = tabWith(l, pane);
  if (t) apply({ ...l, shown: t.id, focus: pane });
}
/** The next (1) or previous (-1) tab of the folder in front, around the ends. */
export function cycleTab(by: 1 | -1) {
  const tabs = untracked(() => folderTabs(shownFolder()));
  if (!tabs.length) return;
  const i = tabs.findIndex((t) => t.id === untracked(shownTab));
  showTab(tabs[(i + by + tabs.length) % tabs.length].id);
}
/** The pane on that side of the focused one, in its tab (its group's way only). */
export function focusToward(side: Edge) {
  const l = now();
  const t = tabWith(l, l.focus);
  if (!t || t.panes.length < 2) return;
  const along = (t.split === "row") === (side === "left" || side === "right");
  if (!along) return;
  const i = t.panes.findIndex((p) => p.id === l.focus) + (side === "left" || side === "top" ? -1 : 1);
  if (i >= 0 && i < t.panes.length) focusPane(t.panes[i].id);
}
/** A view tab's session (UX A23): the one in front when it was opened, named in its title. Forgets closed tabs. */
const viewFor = new Map<string, string>();
export const viewSessionOf = (tab: string) => viewFor.get(tab);
/** A view's tab (a view placed `tab`), on the session in front; shows the one already open, moved to that session. */
export function openViewTab(key: string, title: string) {
  const l = now();
  const { lay, session } = viewOnSession(l, viewIn(l, key, title, fresh), title);
  for (const id of viewFor.keys()) if (!lay.tabs.some((t) => t.id === id)) viewFor.delete(id);
  if (session && lay.shown) viewFor.set(lay.shown, session);
  apply(lay);
}

// ── Extension panes (decision 0184): the kinds the host says are installed, and the moves a view asks for ────────

/** A pane kind an extension declares (`[pane.<id>]`), as the host's `paneKinds` lists it. */
export interface PaneKind {
  kind: string;
  ext: string;
  pane: string;
  title: string;
  icon?: string;
  items: boolean;
  once?: "tab" | "folder";
  /** The endings of the files it shows (`[opens]`, decision 0212), and with them the extension's version and whose it is. */
  opens?: string[];
  version?: string;
  /** A folder's own extension brings it. */
  workspace?: true;
}
/** A header button an extension declares (`[action.<id>]`): `run` is a command, run on that extension's behalf. */
export interface PaneAction {
  id: string;
  ext: string;
  on: string;
  icon: string;
  title: string;
  when: string;
  run: string;
}
export const paneKinds = signal<PaneKind[]>([]);
export const paneActions = signal<PaneAction[]>([]);
/** False until the host's first `paneKinds`: a restored pane says nothing (not "missing") until the extensions are known. */
export const kindsKnown = signal(false);
const takeKinds = (k: any) => {
  if (!Array.isArray(k?.kinds)) return;
  batch(() => {
    paneKinds.set(k.kinds);
    paneActions.set(Array.isArray(k.actions) ? k.actions : []);
    kindsKnown.set(true);
  });
};
on("paneKinds", takeKinds);
// A shell loaded again (`--dev`) after the host sent them: asked once; a host that has no such call stays silent.
call("paneKinds").then(takeKinds, () => undefined);
export const kindOf = (kind: string | undefined) => paneKinds().find((k) => k.kind === kind);
/** An extension pane that draws nothing of its own: its kind is not installed, or the copy that draws it (`key`, `viewing.ts`' `drawKey`) does not run (stopped, refused, asking for more). */
export function extOff(p: Pane, key: string): "missing" | ViewInfo | null {
  if (p.kind === undefined) return null;
  if (kindsKnown() && !kindOf(p.kind)) return "missing";
  const v = views().find((x) => x.key === key);
  return v && !["ready", "stale", "building"].includes(v.state ?? "ready") ? v : null;
}
/** What `openPane` was given as `props`, by pane: sent with what the copy reads of itself (`viewProps` replaces). Not saved. */
export const openedProps = new Map<string, Record<string, unknown>>();
/** Run on behalf of an extension (a header action's `run`): the shell's `runAsked`, set by `main.tsx`. */
export const paneHooks: { run?: (ext: string, name: string, args: string[], later: (r: { ok: boolean; error?: string; refused?: { why: string; fix: string } }) => void) => { ok: boolean; error?: string; refused?: { why: string; fix: string } } | null } = {};

const folderOfTab = (t: DeskTab) => untracked(() => tabFolder(t));
/** The kind's declared `once`, `items`, title and icon, under what the call says. */
function withKind(kind: string, o: PaneOpts): PaneOpts {
  const k = untracked(() => kindOf(kind));
  return { ...o, once: o.once ?? k?.once, items: o.items ?? k?.items, title: o.title ?? k?.title, icon: o.icon ?? k?.icon };
}
const paneOf = (pane: string): Pane | undefined => tabWith(now(), pane)?.panes.find((p) => p.id === pane);

/** An extension pane of `kind`: the one `once` finds, else a new one beside `of` (or the focused pane) or in a tab of its own. Answers its id. */
export function openExtPane(kind: string, o: PaneOpts = {}, props?: Record<string, unknown>): string {
  const r = openPaneIn(now(), kind, withKind(kind, o), fresh(), folderOfTab);
  if (props) openedProps.set(r.pane, props);
  apply(r.lay);
  return r.pane;
}
/** `item` shown in the pane of `kind` (opened when there is none); an item open already is shown and updated. Answers the pane's id. */
export function openExtItem(kind: string, item: Item, o: PaneOpts = {}): string {
  const r = openItemIn(now(), kind, item, withKind(kind, o), fresh(), folderOfTab);
  apply(r.lay);
  return r.pane;
}
export const showExtItem = (pane: string, item: string) => apply(showItemIn(now(), pane, item));
export const updateExtItem = (pane: string, item: string, patch: Partial<Omit<Item, "id">>) => apply(updateItemIn(now(), pane, item, patch));
export const setExtPane = (pane: string, patch: { title?: string; icon?: string; badge?: string; state?: string }) => apply(setPaneIn(now(), pane, patch));
export const findExtPanes = (q: { kind?: string; tab?: string }) => findPanesIn(now(), q);
/** `pane` to the end of `tab`; no tab: a tab of its own. A string: why not (nothing moved). */
export function moveExtPane(pane: string, tab?: string): string | undefined {
  if (tab === undefined) return void paneToNewTab(pane);
  const r = movePaneIn(now(), pane, tab);
  if (typeof r === "string") return r;
  apply(r);
}
/** Asks first (the app's dialog, decision 0184 §5) when `dirty` holds a title; resolves whether it went. */
function askDiscard(dirty: string[], go: () => void): Promise<boolean> {
  if (!dirty.length) return (go(), Promise.resolve(true));
  const what = dirty.length === 1 ? dirty[0] : `${dirty[0]} and ${dirty.length - 1} more`;
  return new Promise((done) =>
    confirm({
      title: `Close ${what}?`,
      text: `${what} ${dirty.length === 1 ? "has" : "have"} unsaved changes.`,
      yes: "Discard",
      act: () => (go(), done(true)),
      no: () => done(false),
    }),
  );
}
/** An item closed; one with unsaved changes asks first. Resolves whether it closed. */
export function closeExtItem(pane: string, item: string): Promise<boolean> {
  const i = paneOf(pane)?.items?.find((x) => x.id === item);
  if (!i) return Promise.resolve(false);
  return askDiscard(i.dirty ? [i.title] : [], () => apply(closeItemIn(now(), pane, item)));
}
/** An extension pane closed; its unsaved items ask first. */
export function closeExtPane(pane: string): Promise<boolean> {
  const dirty = (paneOf(pane)?.items ?? []).filter((i) => i.dirty).map((i) => i.title);
  return askDiscard(dirty, () => {
    openedProps.delete(pane);
    closePane(pane);
  });
}

// ── Saved: `[[tabs]]` ───────────────────────────────────────────────────────────────────────────────────────────

/** True once `[[tabs]]` was read: nothing is written before (it would write an empty list over the file's). */
let ready = false;
/** What was last read or written, as JSON: the same list is not written again. */
let last = "";
/** Sessions `[[tabs]]` named before the sessions' list came: checked against it when it comes. */
let unchecked: string[] = [];
/** What `tabsSave` gets: `[[tabs]]`, each folder's front tab marked `shown`, and the folder in front. */
const saved = () => ({ tabs: toSaved({ tabs: deskTabs(), shown: shownTab(), focus: null }, new Set(Object.values(lastIn()))), folder: shownFolder() });
/** What `[[tabs]]` and `[[folders]]` said was in front, until the folders are known. */
let restore: { fronts: string[]; front: boolean } | null = null;
function restored() {
  const r = restore;
  if (!r) return;
  restore = null;
  const tabs = untracked(deskTabs);
  const seen: Record<string, string> = {};
  for (const id of r.fronts) {
    const t = tabs.find((x) => x.id === id);
    if (t) seen[untracked(() => tabFolder(t))] ??= id;
  }
  lastIn.set({ ...seen, ...untracked(lastIn) });
  const f = untracked(folders).find((x) => x.shown && x.open)?.name;
  if (r.front && f !== undefined) showFolder(f);
  // What the file holds, as read: not written again.
  last = JSON.stringify(untracked(saved));
}
interface TabsRead {
  tabs?: SavedTab[];
  dropped?: string[];
}
function sayDropped(a: TabsRead | null) {
  const gone = a?.dropped ?? [];
  if (gone.length) say(`${gone[0]}${gone.length > 1 ? ` (and ${gone.length - 1} more)` : ""}. Open the session again from Go to (leader f) or its folder's strip if you still want it.`);
}
/** The first read, waited for by a later one. */
let first: Promise<void> = Promise.resolve();
/** Reads `[[tabs]]` once, at start; a tab whose sessions are gone was dropped by the host, with a warning. */
export function loadTabs(): Promise<void> {
  first = call<TabsRead>("tabs").then(
    (a) => {
      sayDropped(a);
      const known = untracked(loaded) ? untracked(sessions).map((s) => s.name) : null;
      // A press made before the answer stays, after what was saved.
      const mine = now();
      const fronts: string[] = [];
      // The installed views, once known: a tab of one no longer installed is left out, a line each (audit A20).
      const installed = untracked(views).map((v) => ({ key: v.key, title: v.title }));
      const dropped: string[] = [];
      const l = fromSaved(a?.tabs ?? [], known, fresh, fronts, installed.length ? installed : null, dropped);
      for (const line of dropped) say(line);
      // Terminals only: an extension pane's own key is no session, and would go as a gone one.
      if (!known) unchecked = l.tabs.flatMap((t) => t.panes.filter((p) => paneKind(p) === "terminal").map((p) => p.session));
      const kept = mine.tabs.filter((t) => !t.panes.some((p) => whereIn(l, p.session)));
      last = "";
      ready = true;
      // The session shown before the answer (a press, the one that waits) stays shown, in its saved tab if it has one.
      const had = mine.tabs.flatMap((t) => t.panes).find((p) => p.id === mine.focus)?.session;
      const w = had ? whereIn(l, had) : null;
      if (kept.length) apply({ tabs: [...l.tabs, ...kept], shown: mine.shown ?? l.shown, focus: mine.focus ?? l.focus });
      else apply(w ? { ...l, shown: w.tab, focus: w.pane } : l);
      // Each folder's own front tab, and the folder in front, once the folders are known.
      restore = { fronts, front: !kept.length && !w };
      if (untracked(loaded)) restored();
    },
    (e) => say(`✗ The open tabs could not be read: ${explain(e)}. They are not saved this run: fix [[tabs]] in config-ade.toml, then reopen the window.`),
  );
  return first;
}
/** Readings again on their way: the list of sessions changing then is the file's word, no rename and no delete. */
let again = 0;
/**
 * The sessions, then the tabs, read again once config-ade.toml reads after it did not (decision 0200): the file's tabs, and
 * the ones open here it lacks (`rereadIn`). No terminal is started, stopped or attached again. Rejects when either
 * cannot be read; the caller lets tabs be saved (`held`) only after.
 */
export async function readAgain(): Promise<void> {
  again++;
  try {
    await first;
    await load();
    const a = await call<TabsRead>("tabs");
    sayDropped(a);
    untracked(() => {
      const open = now();
      const names = sessions().map((s) => s.name);
      const installed = views().map((v) => ({ key: v.key, title: v.title }));
      const fronts: string[] = [];
      const dropped: string[] = [];
      const file = fromSaved(a?.tabs ?? [], names, fresh, fronts, installed.length ? installed : null, dropped);
      for (const line of dropped) say(line);
      const running = open.tabs.flatMap((t) => t.panes.map((p) => p.session)).filter((s) => stateOf(s) !== "stopped");
      const { lay, ids } = rereadIn(open, file, [...names, ...running]);
      // Each folder's front tab: the one here while it is still open, else the file's.
      const front: Record<string, string> = {};
      for (const id of fronts) {
        const t = lay.tabs.find((x) => x.id === ids[id]);
        if (t) front[tabFolder(t)] ??= t.id;
      }
      for (const [f, id] of Object.entries(lastIn())) if (lay.tabs.some((t) => t.id === id)) front[f] = id;
      lastIn.set(front);
      apply(lay);
      const f = folders().find((x) => x.shown && x.open)?.name;
      if (!open.tabs.length && f !== undefined) showFolder(f);
      // Nothing here the file lacks: it is not written again.
      const rows = (l: Lay) => JSON.stringify(toSaved({ ...l, shown: null }));
      last = rows(lay) === rows(file) ? JSON.stringify(saved()) : "";
      unchecked = [];
      restore = null;
      ready = true;
    });
  } finally {
    again--;
  }
}

/** Starts the saving (debounced 300 ms) and the following of renamed and deleted sessions, once. */
export function watchTabs() {
  let timer: any;
  effect(() => {
    const what = saved();
    const json = JSON.stringify(what);
    // Not before the folders are known: the folder in front would be written as none.
    // Not while config-ade.toml does not read: these tabs are the setup before's, and would go over the file once it does.
    if (held() || !ready || !loaded() || restore || json === last) return;
    last = json;
    clearTimeout(timer);
    timer = setTimeout(() => untracked(held) || call("tabsSave", what).catch((e) => say(`✗ The open tabs are not saved: ${explain(e)}. They show until the window closes.`)), 300);
  });
  let before: { id?: string; name: string }[] | null = null;
  effect(() => {
    if (!loaded()) return;
    // With its id: a rename is told from a delete and a new session by it (`followIn`).
    const after = sessions().map((s) => ({ id: s.id, name: s.name }));
    untracked(() => {
      // Read before the list: a pane naming no session goes. Then a rename follows and a delete goes.
      if (unchecked.length) apply(followIn(now(), unchecked.filter((n) => !after.some((s) => s.name === n)), []));
      unchecked = [];
      restored();
      if (before && !again) apply(followIn(now(), before, after));
    });
    before = after;
  });
}
