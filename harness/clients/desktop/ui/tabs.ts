// What is open (decision 0167, plan 61): the top bar's tabs, each one pane or a group of two or three in a row or a
// column, each pane a session by its NAME; a file tab; a view's tab. Knows nothing of terminals' lifetime: `openSession` asks
// `lifecycle.ts` to start a stopped one, and nothing else crosses. The moves are pure, in `arrange.ts`.
// `[[tabs]]` of config-ade.toml holds them (host `orrery.tabs` / `orrery.tabsSave`): read at start, written as they change.
import { batch, effect, signal, untracked } from "nsh";
import { call, explain } from "app/orrery.js";
import { say } from "app/state.js";
import { start, stateOf } from "./lifecycle.js";
import { folderOf, folders, loaded, sessions, setFolderOpen } from "./sessions.js";
import {
  besideIn,
  closeOthersIn,
  closePaneIn,
  closeRightIn,
  closeTabIn,
  dropIn,
  fileIn,
  followIn,
  navigatedIn,
  webIn,
  fromSaved,
  openIn,
  renameIn,
  reorderIn,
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
/** The folder a tab is under: its own, else its first session's, else the one of the session its file came from. */
export function tabFolder(t: DeskTab): string {
  const all = folders();
  if (t.folder && all.some((f) => f.name === t.folder)) return t.folder;
  const s = t.panes.find((p) => p.web === undefined)?.session ?? t.file?.from;
  return s ? folderOf(s) : (all[0]?.name ?? "");
}
/** The folders with a tab in the top bar, in the sidebar's order. */
export const openFolders = () => folders().filter((f) => f.open).map((f) => f.name);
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
  // A tab that names no folder (a view's, a web page alone) stays under the one it was in (its session may have left it); a new one goes under the one in front.
  const named = (t: DeskTab) => t.folder || t.file?.from || t.panes.some((p) => p.web === undefined);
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
    if (here !== null && was.shown !== shown && !tabs.some((t) => t.id === was.shown) && (!front || tabFolder(front) !== here)) {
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
/** The next (1) or previous (-1) open folder, around the ends. */
export function cycleFolder(by: 1 | -1) {
  const open = untracked(openFolders);
  if (!open.length) return;
  const i = open.indexOf(untracked(shownFolder) ?? "");
  showFolder(open[(i + by + open.length) % open.length]);
}

/** Tracked on the tabs: what draws from it follows them. */
export const whereOpen = (session: string) => whereIn({ tabs: deskTabs(), shown: null, focus: null }, session);
/** Its own new tab (started when it is stopped), or shows the tab that has it. */
export function openSession(session: string): void {
  apply(openIn(now(), session, fresh));
  if (untracked(() => stateOf(session)) === "stopped") void start(session);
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
export const closeTab = (tab: string) => apply(closeTabIn(now(), tab));
export const closeOthers = (tab: string) => apply(closeOthersIn(now(), tab));
export const closeRight = (tab: string) => apply(closeRightIn(now(), tab));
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
/** A web pane right of `pane` (its own tab when that one is full); `url` empty: it asks for an address. */
export const openWeb = (pane: string | null, url = "") => apply(webIn(now(), pane, url, fresh));
/** A web pane went to `url`: its tab's name and what is saved follow. */
export const webNavigated = (pane: string, url: string, title = "") => {
  const l = now();
  const p = tabWith(l, pane)?.panes.find((p) => p.id === pane);
  if (p && (p.web !== url || (p.title ?? "") !== title)) apply(navigatedIn(l, pane, url, title));
};
/** A file tab; shows the one already open. */
export const openFile = (path: string, from?: string) => apply(fileIn(now(), path, from, fresh));
/** A view's tab (a view placed `tab`); shows the one already open. */
export const openViewTab = (key: string, title: string) => apply(viewIn(now(), key, title, fresh));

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
/** Reads `[[tabs]]` once, at start; a tab whose sessions are gone was dropped by the host, with a warning. */
export function loadTabs(): Promise<void> {
  return call<{ tabs?: SavedTab[]; dropped?: string[] }>("tabs").then(
    (a) => {
      const gone = a?.dropped ?? [];
      if (gone.length) say(`${gone[0]}${gone.length > 1 ? ` (and ${gone.length - 1} more)` : ""}. Open the session again from the sidebar if you still want it.`);
      const known = untracked(loaded) ? untracked(sessions).map((s) => s.name) : null;
      // A press made before the answer stays, after what was saved.
      const mine = now();
      const fronts: string[] = [];
      const l = fromSaved(a?.tabs ?? [], known, fresh, fronts);
      if (!known) unchecked = l.tabs.flatMap((t) => t.panes.map((p) => p.session));
      const kept = mine.tabs.filter((t) => !t.panes.some((p) => whereIn(l, p.session)) && !(t.file && l.tabs.some((x) => x.file?.path === t.file!.path)));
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
}

/** Starts the saving (debounced 300 ms) and the following of renamed and deleted sessions, once. */
export function watchTabs() {
  let timer: any;
  effect(() => {
    const what = saved();
    const json = JSON.stringify(what);
    // Not before the folders are known: the folder in front would be written as none.
    if (!ready || !loaded() || restore || json === last) return;
    last = json;
    clearTimeout(timer);
    timer = setTimeout(() => call("tabsSave", what).catch((e) => say(`✗ The open tabs are not saved: ${explain(e)}. They show until the window closes.`)), 300);
  });
  let before: string[] | null = null;
  effect(() => {
    if (!loaded()) return;
    const after = sessions().map((s) => s.name);
    untracked(() => {
      // Read before the list: a pane naming no session goes. Then a rename follows and a delete goes.
      if (unchecked.length) apply(followIn(now(), unchecked.filter((n) => !after.includes(n)), []));
      unchecked = [];
      restored();
      if (before) apply(followIn(now(), before, after));
    });
    before = after;
  });
}
