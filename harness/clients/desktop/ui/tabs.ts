// What is open (decision 0167, plan 61): the top bar's tabs, each one pane or a group of two or three in a row or a
// column, each pane a session by its NAME; an extension's pane; a view's tab. Knows nothing of terminals' lifetime: `openSession` asks
// `lifecycle.ts` to start a stopped one, and nothing else crosses. The moves are pure, in `arrange.ts`.
// `[[tabs]]` of config-ade.toml holds them (host `orrery.tabs` / `orrery.tabsSave`): read at start, written as they change.
import { batch, computed, effect, signal, untracked } from "nsh";
import { onChange } from "app/changed.js";
import { call, explain, on, post } from "app/orrery.js";
import { LOCAL, followed, machines, popup, say, tabs as terminals, views, type ViewInfo } from "app/state.js";
import { question, type Question } from "./bits.js";
import { confirm, start, stateOf } from "./lifecycle.js";
import { plainLine } from "./lines.js";
import { pinnedStays } from "./pins.js";
import { drawnFolders, folderOf, folders, load, loaded, moveFolder, placeKinds, placesAway, removeFolder, savePlace, sessionFolders, sessions, setFolderOpen, setFolderPinned, shownFolders } from "./sessions.js";
import { held, saveRefusal } from "./trouble.js";
import { namesIn, onOwner, theFiles, unsavedIn, unsavedLine, viewOnSession } from "./unsaved.js";
import {
  closeItemIn,
  findPanesIn,
  movePaneIn,
  noteIn,
  openItemIn,
  openPaneIn,
  paneKind,
  setPaneIn,
  showItemIn,
  updateItemIn,
  type Item,
  type Owner,
  type Pane,
  type PaneOpts,
  besideIn,
  bindIn,
  closeOthersIn,
  closePaneIn,
  closeRightIn,
  closeTabIn,
  dropIn,
  followFolders,
  followIn,
  fromSaved,
  goneIn,
  isExt,
  keepPlaces,
  openIn,
  placeIn,
  renameIn,
  renamedIn,
  reorderIn,
  rereadIn,
  sameMachine,
  splitIn,
  swapIn,
  tabWith,
  toNewTabIn,
  toSaved,
  viewIn,
  whereIn,
  type DeskTab,
  type Edge,
  type FolderRow,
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
/** The folder of sessions last in front: what opens while a place is in front goes there. */
const lastOwn = signal<string | null>(null);
/** The folder a tab is under: its own, else its first session's; "" for a page that is away. */
export function tabFolder(t: DeskTab): string {
  if (away(t)) return "";
  if (t.folder && folders().some((f) => f.name === t.folder)) return t.folder;
  // Only a terminal's session names a folder: an extension pane's `pane:<id>` (a web page's too) is none.
  const s = t.panes.find((p) => paneKind(p) === "terminal")?.session;
  return s ? folderOf(s) : (sessionFolders()[0]?.name ?? "");
}
/** The folders with a tab in the top bar, in the sidebar's order. */
export const openFolders = () => shownFolders().filter((f) => f.open).map((f) => f.name);
const isPinned = (name: string) => untracked(folders).some((f) => f.name === name && f.pinned);
/** The folder in front: the shown tab's, else the one last picked, else the first open one of sessions. */
export function shownFolder(): string | null {
  const t = deskTabs().find((x) => x.id === shownTab());
  if (t) return tabFolder(t);
  const open = openFolders();
  const f = frontFolder();
  return f !== null && open.includes(f) ? f : (open.find((n) => !viewOf(n)) ?? null);
}
/** The folder of sessions in front, or the last one that was while a place is: where a session or a pane made now goes. Null: there is none. */
export function sessionFront(): string | null {
  const own = sessionFolders();
  const name = [shownFolder(), lastOwn()].find((n) => own.some((f) => f.name === n));
  return name ?? (own.find((f) => f.open) ?? own.find((f) => f.shown) ?? own[0])?.name ?? null;
}
/** The tabs under `folder`, in their order. */
export const folderTabs = (folder: string | null) => (folder === null ? [] : deskTabs().filter((t) => tabFolder(t) === folder));

// ── Places (`[[folders]] view`): a folder an extension fills. The rule is `arrange.ts`' `keepPlaces` ───────────────

/** Each place's pane kind, by its name. */
const kinds = computed(() => new Map(folders().flatMap((f) => (f.view ? [[f.name, f.view] as const] : []))));
/** The pane kind that fills the folder; undefined: it is one of sessions (or none). */
const viewOf = (name: string | undefined) => (name === undefined ? undefined : kinds().get(name));
/**
 * A place's page while its place is not here: a repository's list of folders is shown (it may have a folder of that
 * name), or the person's own extension does not bring its kind (off, or a repository's own took its id). Neither drawn,
 * run nor told to a view: its address is the person's. It stays in the list, so `[[tabs]]` keeps it.
 */
const away = (t: DeskTab) => !!t.folder && t.panes.every(isExt) && (placesAway().has(t.folder) || (!!viewOf(t.folder) && placeKinds()?.has(viewOf(t.folder)!) === false));
/** The tabs the window has: every one but the pages that are away. */
export const liveTabs = computed(() => deskTabs().filter((t) => !away(t)));
/** A place, to draw it: its page's kind and icon, and the page itself (its `badge`) once it has one. Null: a folder of sessions. */
export function placeOf(name: string): { kind: string; icon?: string; page?: Pane } | null {
  const kind = viewOf(name);
  return kind ? { kind, icon: kindOf(kind)?.icon, page: deskTabs().find((t) => t.folder === name)?.panes[0] } : null;
}
/** The places whose page runs, by tab: shown since the app opened, or just made by `openFolder`, and not closed since. */
const running = signal<ReadonlySet<string>>(new Set());
const run = (tab: string) => untracked(running).has(tab) || running.set(new Set([...untracked(running), tab]));
/** The tabs whose extension panes get a copy: all, but a place not opened yet. None before the sessions are known (a copy asks its session's machine at once), nor a place before the kinds are. */
export const runningTabs = () => (loaded() ? liveTabs().filter((t) => !viewOf(t.folder) || (placeKinds() !== null && running().has(t.id))) : []);
export const inPlace = (t: DeskTab) => !!viewOf(t.folder);
/** The place `pane` is the page of, by name. */
export const placeWith = (pane: string): string | undefined => untracked(() => deskTabs().find((t) => inPlace(t) && t.panes.some((p) => p.id === pane))?.folder);
const mended = (next: Lay): Lay =>
  untracked(() => {
    const l = keepPlaces(now(), next, kinds(), sessionFront(), fresh);
    // Close others takes what is drawn: a page that is away stays.
    const lost = deskTabs().filter((t) => away(t) && !l.tabs.some((x) => x.id === t.id));
    return lost.length ? { ...l, tabs: [...l.tabs, ...lost] } : l;
  });

// ── The session of an extension's pane, view tab and dialog (decision 0219). The rules are `arrange.ts`' ───────────

/** The machine of a session: its row's, else its terminal's. */
const machineOf = (name: string): string | undefined => {
  const s = sessions().find((x) => x.name === name);
  return s ? (s.machine ?? LOCAL) : terminals().find((t) => t.kind !== "view" && t.name === name)?.machine;
};
/** What a machine's name stands for now: its route, its address and the relay's id for it; undefined: it is not listed (yet). */
const atOf = (name: string): string | undefined => {
  const m = machines().find((x) => x.name === name && !x.unused);
  return m && (m.local ? "" : [m.how, m.detail ?? m.ssh, m.id].join(" "));
};
const NONE: Owner = { session: "", machine: LOCAL };
const owned = (session: string | undefined): Owner | undefined => {
  const machine = session === undefined ? undefined : machineOf(session);
  if (machine === undefined) return undefined;
  const at = atOf(machine);
  return { session: session!, machine, ...(at === undefined ? {} : { at }) };
};
/** For a restored pane alone in its tab: its folder's first session, when all of them are on one machine. */
function alone(t: DeskTab): Owner | undefined {
  const rows = sessions().filter((s) => folderOf(s.name) === tabFolder(t));
  if (new Set(rows.map((s) => s.machine ?? LOCAL)).size > 1) return undefined;
  return owned(rows[0]?.name) ?? NONE;
}
const bound = (l: Lay): Lay => untracked(() => (loaded() ? noteIn(bindIn(l, (t) => away(t) || inPlace(t), alone, owned), atOf) : l));
/** Each tab's pane whose session the views follow (its id: a rename keeps it). */
const had = new Map<string, string>();
/** The session the views read: a view tab's own, else the focused terminal's. An extension's pane is no session: the views keep the one they had in this tab. */
export function frontSession(): string | undefined {
  const d = deskTabs().find((t) => t.id === shownTab());
  if (d?.view) return d.view.owner?.gone ? undefined : d.view.owner?.session || undefined;
  const ps = (d?.panes ?? []).filter((p) => !isExt(p));
  const of = ps.find((p) => p.id === focusedPane()) ?? ps.find((p) => p.id === had.get(d!.id)) ?? ps[0];
  for (const id of had.keys()) if (!deskTabs().some((t) => t.id === id)) had.delete(id);
  if (of) had.set(d!.id, of.id);
  return of?.session;
}
/** The session the views that follow the focus read, by the shell's last word to them. */
const followedOwner = () => (followed() && followed()!.kind !== "view" ? owned(followed()!.name) : undefined);
/** The last one there was: a panel still shows its files once it closed. */
let lastFollowed: Owner | undefined;
/** The session of what such a view opens. With none there, this computer; never for what is still shown of another machine: its calls are refused. */
const inFront = (): Owner => followedOwner() ?? owned(frontSession()) ?? (lastFollowed && lastFollowed.machine !== LOCAL ? { ...lastFollowed, gone: true } : NONE);
/** The dialog open now, as a view's tab: on the session in front as it opened, until it closes. */
const dialog = signal<DeskTab | null>(null);
/** The dialog `key` is on `session` (none given: the one in front). */
export const dialogOn = (key: string, session?: string) =>
  untracked(() => dialog.set({ id: "dialog", split: "row", panes: [], view: { key, title: "", owner: owned(session ?? frontSession()) ?? (session === undefined ? followedOwner() : undefined) } }));
/** The session of the dialog open now, if it is on one. */
export const dialogOwner = (): Owner | undefined => dialog()?.view?.owner;
/** Follows the dialog as it opens and closes. */
export const watchDialog = () =>
  effect(() => {
    const key = popup();
    if (!key) return dialog.set(null);
    if (untracked(dialog)?.view?.key !== key) dialogOn(key);
  });
/**
 * The session of what a view opens (`o.of`: the pane it opens it beside; `from`: the view that asks): that pane's, else
 * the view's own, else the one the view follows (`inFront`).
 */
export function ownerFor(of?: string, from?: string): Owner | undefined {
  return untracked(() => {
    const all = deskTabs().flatMap((t) => t.panes);
    const pane = (of && all.find((p) => p.id === of)) || all.find((p) => isExt(p) && from?.endsWith(`@${p.id}`));
    if (pane && isExt(pane)) return placeWith(pane.id) === undefined ? pane.owner : NONE;
    const view = [...deskTabs(), dialog()].find((t) => t?.view?.owner && t.view.key === from)?.view;
    // A terminal's pane whose session is not known: refused, not read here.
    return pane ? (owned(pane.session) ?? { session: pane.session, machine: LOCAL, gone: true }) : (view?.owner ?? inFront());
  });
}
/** What stands now on a session that went is marked, and what has none takes one. */
function rebind() {
  const l = now();
  const next = bound(goneIn(l, owned));
  if (next !== l) deskTabs.set(next.tabs);
  followDialog((d) => noteIn(goneIn(d, owned), atOf));
}
function followDialog(f: (l: Lay) => Lay) {
  const d = dialog();
  if (d) dialog.set(f({ tabs: [d], shown: null, focus: null }).tabs[0]);
}
const unsaved = (p?: Pane) => (p?.items ?? []).filter((i) => i.dirty).map((i) => i.title);
/** Why the person's close leaves a place there, said. True: it is one. */
function stays(name: string | undefined): boolean {
  const view = untracked(() => viewOf(name));
  if (!view) return false;
  say(`${name} stays: ${untracked(folders).filter((f) => f.view === view).length > 1 ? "delete the folder" : "turn it off"} from its menu`);
  return true;
}
/** `folder`'s page made, behind what is in front, and started; answers the pane's id. */
export function addPlace(folder: string, kind: string, o: PaneOpts = {}): string {
  const id = fresh();
  const next = placeIn(now(), folder, kind, withKind(kind, o), id);
  run(next.tabs[next.tabs.length - 1].id);
  apply(next);
  return id;
}
/**
 * Deletes a place and its page, unsaved items asked first. Resolves with what puts both back (in its place in the list,
 * not pinned), or null when it was kept; rejects with the host's words (a pinned one, the last of a running extension).
 */
export async function deletePlace(name: string): Promise<(() => Promise<void>) | null> {
  const list = untracked(folders);
  const row = list.find((f) => f.name === name);
  if (!row?.view) return null;
  const tab = untracked(deskTabs).find((t) => t.folder === name);
  if (!(await askDiscard(unsaved(tab?.panes[0]), () => undefined))) return null;
  await removeFolder(name);
  const next = list[list.indexOf(row) + 1]?.name;
  return async () => {
    await savePlace(name, row.view!, false, row.description);
    if (tab) apply({ ...now(), tabs: [...now().tabs, tab] });
    if (next !== undefined && untracked(folders).some((f) => f.name === next)) await moveFolder(name, next);
  };
}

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
  let shown, focus;
  ({ tabs, shown, focus } = bound(mended({ tabs, shown: next.shown, focus: next.focus })));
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
      if (!viewOf(f)) lastOwn.set(f);
      if (t && lastIn()[f] !== t.id) lastIn.set({ ...lastIn(), [f]: t.id });
      wake();
      // A session opened in a closed folder opens the folder.
      if (t && folders().some((x) => x.name === f && !x.open)) void setFolderOpen(f, true).catch(() => undefined);
    });
  });
}
/** The place in front runs. Not before the folder in front is the saved one: a start would load another's page. */
function wake() {
  const t = untracked(deskTabs).find((x) => x.id === untracked(shownTab));
  if (t && !restore && untracked(() => inPlace(t))) run(t.id);
}
/** A folder in front (opened in the top bar when it was closed), on the tab it last showed; a place never opened gets its page here. */
export function showFolder(name: string) {
  const view = untracked(() => viewOf(name));
  if (view && !untracked(deskTabs).some((t) => t.folder === name)) addPlace(name, view);
  if (untracked(folders).some((f) => f.name === name && !f.open)) void setFolderOpen(name, true).catch((e) => say(`✗ ${explain(e)}`));
  const l = now();
  const mine = untracked(() => l.tabs.filter((t) => tabFolder(t) === name));
  const t = mine.find((x) => x.id === untracked(lastIn)[name]) ?? mine[0];
  frontFolder.set(name);
  if (!view) lastOwn.set(name);
  if (t) showTab(t.id);
  else
    batch(() => {
      shownTab.set(null);
      focusedPane.set(null);
    });
}
/** A folder's tab closed in the top bar: the folder, its sessions and its tabs stay; the sidebar opens it again. A place's page stops: its unsaved items ask first. */
export function closeFolder(name: string) {
  // A pinned folder stays: said before anything moves (the host refuses it too).
  if (isPinned(name)) return say(`✗ ${pinnedStays(name)}`);
  const dirty = untracked(() => viewOf(name)) ? untracked(deskTabs).filter((t) => t.folder === name).flatMap((t) => t.panes.flatMap(unsaved)) : [];
  void askDiscard(dirty, () => {
    if (dirty.length) deskTabs.update((l) => l.map((t) => (t.folder === name ? { ...t, panes: t.panes.map((p) => ({ ...p, items: p.items?.map((i) => ({ ...i, dirty: false })) })) } : t)));
    hideFolder(name);
  });
}
function hideFolder(name: string) {
  const open = untracked(openFolders);
  const at = open.indexOf(name);
  const front = untracked(shownFolder) === name;
  // A closed place has no page: a hidden one could play on, with nothing on the screen that says so.
  const its = untracked(deskTabs).filter((t) => t.folder === name).map((t) => t.id);
  running.update((s) => new Set([...s].filter((id) => !its.includes(id))));
  void setFolderOpen(name, false).catch((e) => say(`✗ ${explain(e)}`));
  if (!front) return;
  const rest = open.filter((f) => f !== name);
  const next = rest[Math.min(at, rest.length - 1)];
  if (next !== undefined) return showFolder(next);
  showNone();
}
const showNone = () =>
  batch(() => {
    frontFolder.set(null);
    shownTab.set(null);
    focusedPane.set(null);
  });
/** An open folder of sessions in front: `name` when it is one, else the first; none open: nothing is. */
function showSessions(name?: string | null) {
  const open = untracked(() => openFolders().filter((f) => !viewOf(f)));
  const to = name && open.includes(name) ? name : open[0];
  showNone();
  if (to !== undefined) showFolder(to);
}
/**
 * Pins or unpins a folder, and says so. Nothing moves before the host's answer: one move, and none on a refusal. The
 * folder in front stays in front. `at`: a drag, which puts it above the folder `before` in the same save. Resolves
 * whether it was done.
 */
export function pinFolder(name: string, pinned: boolean, at?: { before: string | null }): Promise<boolean> {
  const no = saveRefusal();
  if (no) return (say(`✗ ${name} is ${pinned ? "not pinned" : "still pinned"}: ${no}`), Promise.resolve(false));
  // The window cannot change a repository's list of folders (its menu has Pin off; this is `pin-folder`'s way here).
  if (pinned && untracked(folders).some((f) => f.name === name && f.workspace))
    return (say(`✗ ${name} is set by this repository's config-ade.toml, so it is not pinned: pin a folder of your own, or move its [[folders]] rows to your config-ade.toml.`), Promise.resolve(false));
  // Held by name: with no tab shown and none picked, the front is the bar's first folder, which a pin changes.
  const front = untracked(shownFolder);
  if (front !== null) frontFolder.set(front);
  return (at ? moveFolder(name, at.before, pinned) : setFolderPinned(name, pinned)).then(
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
export const closePane = (pane: string) => stays(placeWith(pane)) || apply(closePaneIn(now(), pane));
/** A move that drops tabs: the unsaved items of the panes it drops ask first (as a pane's ✕ does). Resolves whether it went. */
const dropping = (next: Lay) => askDiscard(unsavedIn(now(), mended(next)), () => apply(next));
export const closeTab = (tab: string): Promise<boolean> => {
  const t = now().tabs.find((x) => x.id === tab);
  return t && untracked(() => inPlace(t)) && stays(t.folder) ? Promise.resolve(false) : dropping(closeTabIn(now(), tab));
};
export const closeOthers = (tab: string) => dropping(closeOthersIn(now(), tab));
export const closeRight = (tab: string) => dropping(closeRightIn(now(), tab));
/** What each extension's surfaces say is unsaved (`setShared("unsaved", names)`): a surface has no pane, so no item to mark. */
const said = signal<Record<string, string[]>>({});
const takeSaid = (s: any) => {
  if (s?.key === "unsaved") said.update((all) => ({ ...all, [String(s.ext)]: namesIn(s.value).map(plainLine).filter(Boolean) }));
};
on("view.shared", takeSaid);
// What was said before this shell started (a reload): the host kept it.
call<any[]>("viewShared").then((all) => (all ?? []).forEach(takeSaid), () => undefined);
/** Every file not saved now, `[what holds it, its name]`: the open panes' items, then what loaded extensions say. `only`: one extension's. */
const unsavedFiles = (only?: string) => [
  ...deskTabs().flatMap((t) => t.panes.filter((p) => !only || p.kind?.startsWith(`${only}:`)).flatMap((p) => (p.items ?? []).filter((i) => i.dirty).map((i) => [`${p.id} ${i.id}`, i.title]))),
  // Named by its extension, as its notices are: nothing in the window shows that file's name.
  ...Object.entries(said()).flatMap(([ext, names]) => ((!only || ext === only) && views().some((v) => v.ext === ext) ? names.map((name) => [ext, `${ext}: ${name}`]) : [])),
];
/** Their names: what every way out asks about, and what the host holds an update back for (`orrery.unsaved`). `only`: one extension's. */
export const unsavedNow = (only?: string) => unsavedFiles(only).map(([, name]) => name);
/** The quit's question was asked and not answered. */
let quitting = false;
/** Quitting: the unsaved files ask first, in one question however often it is asked; `go` runs once answered yes (at once when none). */
export function askBeforeQuit(go: () => void) {
  // With no question showing, it was closed with no answer.
  if (quitting && untracked(question)) return;
  quitting = true;
  void askDiscard(untracked(unsavedNow), go).then(() => (quitting = false));
}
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
/**
 * A view's tab read back from `[[tabs]]`, shown for the first time: on `session`, the one in front until then; none
 * (the first tab in front), on the one a pane alone in its folder takes. It never follows the front: neither known, its calls are refused.
 */
export function onSession(tab: string, session: string | undefined) {
  const l = now();
  const t = l.tabs.find((x) => x.id === tab);
  const owner = untracked(() => owned(session) ?? (t && alone(t)));
  if (t?.view && owner) apply(onOwner(l, tab, t.view.title, owner));
}
/**
 * A view's tab (a view placed `tab`), on the session in front; shows the one already open, moved to that session. Not
 * while its extension says something is unsaved: on another session a save would write over that one's file of the same path.
 */
export function openViewTab(key: string, title: string) {
  const l = now();
  const opened = viewIn(l, key, title, fresh);
  const view = (x: Lay) => x.tabs.find((t) => t.view?.key === key)?.view;
  const moved = untracked(() => {
    const next = viewOnSession(l, opened, title, owned);
    return view(next)?.owner ? next : onOwner(next, next.shown!, title, inFront());
  });
  const [was, to] = [view(l)?.owner, view(moved)!.owner!];
  const names = untracked(said)[key.split(":")[0]] ?? [];
  if (!was || !names.length || (was.gone ? sameMachine(was, to) : was.session === to.session)) return apply(moved);
  const named = (o: Owner) => (o.machine === LOCAL ? o.session || LOCAL : `${o.session} on ${o.machine}`);
  apply(opened);
  say(`✗ ${title} stays on ${named(was)}: ${unsavedLine(names)} Save first, then open it again from ${named(to)}.`);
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
  /** What its extension is called in the list. */
  extTitle?: string;
  /** It may fill a folder (`[app.folder]`), the person's own extension's only; `many`: more than one. */
  folder?: { many: boolean };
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
    placeKinds.set(new Set((k.kinds as PaneKind[]).filter((x) => x.folder).map((x) => x.kind)));
    paneActions.set(Array.isArray(k.actions) ? k.actions : []);
    kindsKnown.set(true);
  });
};
on("paneKinds", takeKinds);
// A shell loaded again (`--dev`) after the host sent them: asked once; a host that has no such call stays silent.
call("paneKinds").then(takeKinds, () => undefined);
export const kindOf = (kind: string | undefined) => paneKinds().find((k) => k.kind === kind);
/** Whether a pane has a strip of items: a restored one holds an empty list whatever its kind, and a kind with no items has none to show. */
export const itemed = (p: Pane) => !!p.items && (p.items.length > 0 || kindOf(p.kind)?.items !== false);
/** An extension pane that draws nothing of its own: its kind is not installed, or the copy that draws it (`key`, `viewing.ts`' `drawKey`) does not run (stopped, refused, asking for more). */
export function extOff(p: Pane, key: string): "missing" | ViewInfo | null {
  if (p.kind === undefined) return null;
  if (kindsKnown() && !kindOf(p.kind)) return "missing";
  const v = views().find((x) => x.key === key);
  return v && !["ready", "stale", "building"].includes(v.state ?? "ready") ? v : null;
}
/** What `openPane` was given as `props`, by pane: sent with what the copy reads of itself (`viewProps` replaces). Not saved. */
export const openedProps = new Map<string, Record<string, unknown>>();
/** `run`: on behalf of an extension (a header action's `run`), the shell's `runAsked`, set by `main.tsx`. `openFolder`: a view's `desk.openFolder`, set by `session-actions.ts`. */
export const paneHooks: { openFolder?: (args: Record<string, unknown>) => Promise<{ folder: string; pane: string }>; run?: (ext: string, name: string, args: string[], later: (r: { ok: boolean; error?: string; refused?: { why: string; fix: string } }) => void) => { ok: boolean; error?: string; refused?: { why: string; fix: string } } | null } = {};

const folderOfTab = (t: DeskTab) => untracked(() => tabFolder(t));
/** The kind's declared `once`, `items`, title and icon, under what the call says. */
function withKind(kind: string, o: PaneOpts): PaneOpts {
  const k = untracked(() => kindOf(kind));
  return { ...o, once: o.once ?? k?.once, items: o.items ?? k?.items, title: o.title ?? k?.title, icon: o.icon ?? k?.icon };
}
/** No `once` finds a place's page (it would come to the front unasked), but the one in front that names itself (`of`). */
const passed = (o: PaneOpts) => (t: DeskTab) => untracked(() => away(t) || inPlace(t) && !(t.id === shownTab() && t.panes.some((p) => p.id === o.of)));
const paneOf = (pane: string): Pane | undefined => tabWith(now(), pane)?.panes.find((p) => p.id === pane);

/** An extension pane of `kind`: the one `once` finds, else a new one beside `of` (or the focused pane) or in a tab of its own. Answers its id. */
export function openExtPane(kind: string, o: PaneOpts = {}, props?: Record<string, unknown>): string {
  const r = openPaneIn(now(), kind, withKind(kind, o), fresh(), folderOfTab, passed(o));
  if (props) openedProps.set(r.pane, props);
  apply(r.lay);
  return r.pane;
}
/** `item` shown in the pane of `kind` (opened when there is none); an item open already is shown and updated. Answers the pane's id. */
export function openExtItem(kind: string, item: Item, o: PaneOpts = {}): string {
  const r = openItemIn(now(), kind, item, withKind(kind, o), fresh(), folderOfTab, passed(o));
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
/** A name from a view as a question shows it: the host's cleaning and cap (`orrery.unsaved`). */
const shownName = (name: string) => [...plainLine(name)].slice(0, 60).join("").trimEnd() || "A file";
/** Asks first (the app's dialog, decision 0184 §5) when `dirty` holds a title; resolves whether it went. `words`: what the question says of `names` instead. */
export function askDiscard(dirty: string[], go: () => void, words?: (names: string[]) => Partial<Question>): Promise<boolean> {
  if (!dirty.length) return (go(), Promise.resolve(true));
  const names = dirty.map(shownName);
  return new Promise((done) =>
    confirm({
      title: `Close ${theFiles(names)}?`,
      text: unsavedLine(names),
      yes: "Discard",
      ...words?.(names),
      act: () => (go(), done(true)),
      no: () => done(false),
    }),
  );
}
/**
 * Turning extensions off, updating or removing them closes their views: asks first when one holds something unsaved, or
 * when there is `more` to say. `loss`: what becomes of the unsaved text. `last`: the question's last sentence.
 */
export function askExts(exts: readonly string[], q: { title: string; yes: string; more?: string; loss?: string; last?: string }, go: () => void) {
  const names = untracked(() => exts.flatMap((e) => unsavedNow(e))).map(shownName);
  if (!names.length && !q.more) return go();
  const unsaved = names.length ? `${unsavedLine(names)} ${q.loss ?? "Save first, or they are lost."}` : "";
  confirm({ title: q.title, text: [q.more, unsaved, q.last].filter(Boolean).join(" "), yes: q.yes, act: go });
}
/** An item closed; one with unsaved changes asks first. Resolves whether it closed. */
export function closeExtItem(pane: string, item: string): Promise<boolean> {
  const i = paneOf(pane)?.items?.find((x) => x.id === item);
  if (!i) return Promise.resolve(false);
  return askDiscard(i.dirty ? [i.title] : [], () => apply(closeItemIn(now(), pane, item, !!placeWith(pane))));
}
/** An extension pane closed; its unsaved items ask first. */
export function closeExtPane(pane: string): Promise<boolean> {
  if (stays(placeWith(pane))) return Promise.resolve(false);
  return askDiscard(unsaved(paneOf(pane)), () => {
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
  // What the file holds may break a place's rule: an older app saved it, or a folder's `view` was written by hand.
  const right = mended(now());
  const asRead = right.tabs === now().tabs;
  if (!asRead) apply(right);
  const tabs = untracked(deskTabs);
  const seen: Record<string, string> = {};
  for (const id of r.fronts) {
    const t = tabs.find((x) => x.id === id);
    if (t) seen[untracked(() => tabFolder(t))] ??= id;
  }
  lastIn.set({ ...seen, ...untracked(lastIn) });
  const f = untracked(drawnFolders).find((x) => x.shown && x.open)?.name;
  if (r.front && f !== undefined) showFolder(f);
  // The first tab of a file that names none in front may be a place's: only the person fronts one.
  else if (r.front && tabs.some((t) => t.id === untracked(shownTab) && untracked(() => away(t) || inPlace(t)))) showSessions();
  else wake();
  // What the file holds, as read: not written again.
  if (asRead) last = JSON.stringify(untracked(saved));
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
      // Each folder's own front tab, and the folder in front, once the folders are known.
      restore = { fronts, front: !kept.length && !w };
      if (kept.length) apply({ tabs: [...l.tabs, ...kept], shown: mine.shown ?? l.shown, focus: mine.focus ?? l.focus });
      else apply(w ? { ...l, shown: w.tab, focus: w.pane } : l);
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
      const f = drawnFolders().find((x) => x.shown && x.open)?.name;
      if (!open.tabs.length && f !== undefined) showFolder(f);
      // Nothing here the file lacks: it is not written again.
      const rows = (l: Lay) => JSON.stringify(toSaved({ ...l, shown: null }));
      last = rows(lay) === rows(file) ? JSON.stringify(saved()) : "";
      unchecked = [];
      restore = null;
      ready = true;
      rebind();
    });
  } finally {
    again--;
  }
}

/** Starts the saving (debounced 300 ms), the following of renamed and deleted sessions and the telling of what is unsaved, once. */
export function watchTabs() {
  let rev = 0;
  const tell = onChange((files: string[][]) => post("unsaved", { names: files.map(([, name]) => name), rev: ++rev }));
  effect(() => tell(unsavedFiles()));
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
  // The place in front went away (its extension is off, a repository's folders are shown): the sessions are in front.
  effect(() => {
    const t = deskTabs().find((x) => x.id === shownTab());
    if (t && loaded() && away(t)) untracked(() => restore || showSessions(lastOwn()));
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
      if (before && !again) {
        const was = before;
        apply(followIn(now(), was, after));
        followDialog((d) => followIn(d, was, after));
      }
    });
    before = after;
  });
  effect(() => {
    const on = followedOwner();
    if (on) lastFollowed = on;
  });
  // After the names are followed: a session with no row ended, one moved to another machine, a restored pane has none yet.
  // And a machine taken away and added again under its name, with another address.
  effect(() => {
    sessions(), terminals(), machines();
    if (loaded()) untracked(() => again || rebind());
  });
  let rows: FolderRow[] | null = null;
  effect(() => {
    if (!loaded()) return;
    const after = folders();
    untracked(() => {
      if (rows && !again && !restore) follow(rows, after);
      rows = after;
    });
  });
}
/** The folders changed: a renamed one keeps its tabs, a place that went takes its page along, and the rule holds for what is one now. */
function follow(rows: FolderRow[], after: FolderRow[]) {
  const moved = renamedIn(rows, after);
  if (moved && lastOwn() === moved[0]) lastOwn.set(moved[1]);
  const [l, back] = [now(), lastOwn()];
  const next = followFolders(l, rows, after);
  if (next === l && mended(l).tabs === l.tabs) return;
  if (l.shown === null || next.tabs.some((t) => t.id === l.shown)) return apply(next);
  // It was in front: the folder of sessions last there is again, never one that is closed.
  showNone();
  apply({ ...next, shown: null, focus: null });
  showSessions(back);
}
