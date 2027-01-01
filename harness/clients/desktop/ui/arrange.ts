// The layout's moves with no drawing and no imports (node runs it as it is, `arrange.test.ts`): every pane view as a
// row a draft changes, and the `[layout]` lists the draft writes (as the terminal's layout mode writes them).

export type Region = "left" | "right" | "below";
/** Where a row is: its pane, or off screen. */
export type Spot = Region | "hidden";
export interface Row {
  key: string;
  title: string;
  region: Region;
  hidden: boolean;
  /** `[layout]` names it but no extension gives it: kept in the file as it is, never moved. */
  installed: boolean;
}
/** `[layout]` as the file has it. */
export interface Lists {
  right?: string[];
  left?: string[];
  below?: string[];
  hidden?: string[];
}

export const PLACES: Record<Region, string> = { left: "pane.left", right: "pane.right", below: "below" };
const REGION: Record<string, Region> = { "pane.left": "left", "pane.right": "right", below: "below" };
export const REGIONS: Region[] = ["right", "left", "below"];

export const spot = (r: Row): Spot => (r.hidden ? "hidden" : r.region);

/** The pane views in the order given, then the ones `[layout]` names that are not installed. */
export function rowsOf(views: { key: string; title: string; place: string }[], hidden: string[], file: Lists = {}): Row[] {
  const rows: Row[] = views.filter((v) => REGION[v.place]).map((v) => ({ key: v.key, title: v.title, region: REGION[v.place], hidden: hidden.includes(v.key), installed: true }));
  for (const region of REGIONS)
    for (const key of file[region] ?? [])
      if (!rows.some((r) => r.key === key)) rows.push({ key, title: key, region, hidden: (file.hidden ?? []).includes(key), installed: false });
  return rows;
}

/** `key` to a pane (last among its new neighbours, as layout mode moves) or off screen; shown again in place. */
export function place(rows: Row[], key: string, to: Spot): Row[] {
  const r = rows.find((x) => x.key === key);
  if (!r || !r.installed) return rows;
  if (to === "hidden" || to === r.region) return rows.map((x) => (x.key === key ? { ...x, hidden: to === "hidden" } : x));
  return [...rows.filter((x) => x.key !== key), { ...r, region: to, hidden: false }];
}

/** `key` swapped with its neighbour in the same spot (only among `among` when given); the same list when it cannot. */
export function shift(rows: Row[], key: string, by: -1 | 1, among?: string[]): Row[] {
  const i = rows.findIndex((x) => x.key === key);
  if (i < 0) return rows;
  const same = (x: Row) => spot(x) === spot(rows[i]) && (!among || among.includes(x.key));
  let j = i + by;
  while (j >= 0 && j < rows.length && !same(rows[j])) j += by;
  if (j < 0 || j >= rows.length) return rows;
  const out = rows.slice();
  [out[i], out[j]] = [out[j], out[i]];
  return out;
}

/** The draft `orrery.layout` writes: each pane's keys in order (hidden ones too), and every hidden key (`others`: ones that are not pane views). */
export function draft(rows: Row[], others: string[] = []): Required<Lists> {
  const keys = (r: Region) => rows.filter((x) => x.region === r).map((x) => x.key);
  const hidden = rows.filter((x) => x.hidden).map((x) => x.key);
  return { right: keys("right"), left: keys("left"), below: keys("below"), hidden: [...others.filter((k) => !rows.some((x) => x.key === k)), ...hidden] };
}

/** The views in the draft's order, each with its new place; the rest (tabs, footers, popups) after them. */
export function order<V extends { key: string; place: string }>(views: V[], rows: Row[]): V[] {
  const pane = rows.flatMap((r) => {
    const v = views.find((x) => x.key === r.key);
    return v ? [{ ...v, place: PLACES[r.region] } as V] : [];
  });
  return [...pane, ...views.filter((v) => !REGION[v.place])];
}

/** The tab row under a point, if any. */
export function dropAt(rects: { region: Region; x: number; y: number; w: number; h: number }[], x: number, y: number): Region | null {
  return rects.find((r) => x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h)?.region ?? null;
}

// ── Views on a session (decision 0164 §6, §7) ────────────────────────────────────────────────────────────────

/** What a session is to its views: its directory is in a git repository; an agent runs in it. */
export interface SessionFacts {
  repo: boolean;
  agent: boolean;
}
/** A view's `shows` (missing: `always`) against a session. */
export function applies(shows: string | undefined, s: SessionFacts): boolean {
  return shows === "repository" ? s.repo : shows === "agent" ? s.agent : true;
}
/** A view's icon (its tab, its button, the pane switcher): its `[surface] icon`, else the board's for Files, Changes and
 *  Review, else a panel. */
const VIEW_ICON: Record<string, string> = { files: "folder-open", changes: "commit", review: "chat" };
export const viewIcon = (v: { ext: string; icon?: string }): string => v.icon ?? VIEW_ICON[v.ext] ?? "panel";

/** The Changes view: a dialog over the window, never the pane's panel. */
export const isChanges = (v: { ext: string }) => v.ext === "changes";
/**
 * A pane's buttons: the views placed right (`[layout] right`'s order), then the ones placed left (the desktop has no
 * left column), hidden ones out, each kept only when it applies to the session.
 */
export function buttonsFor<V extends { key: string; place: string; shows?: string }>(views: V[], hidden: string[], s: SessionFacts): V[] {
  const ok = (v: V) => !hidden.includes(v.key) && applies(v.shows, s);
  return [...views.filter((v) => v.place === "pane.right" && ok(v)), ...views.filter((v) => v.place === "pane.left" && ok(v))];
}
/** The Files extension's editor pane (decision 0184): what an old saved file tab is read as. */
export const FILES_PANE = "files:editor";
/** The views a session can open as a tab (the pane menu's Open view): placed `tab`, not hidden, applying to it. */
export function tabViewsFor<V extends { key: string; place: string; shows?: string }>(views: V[], hidden: string[], s: SessionFacts): V[] {
  return views.filter((v) => v.place === "tab" && !hidden.includes(v.key) && applies(v.shows, s));
}
/** `dir` with the home folder as `~` (either slash, a Windows drive in either case). */
export function shortDir(dir: string, home: string): string {
  const d = dir.replace(/\\/g, "/").replace(/\/+$/, "");
  const h = home.replace(/\\/g, "/").replace(/\/+$/, "");
  if (!h) return d || "~";
  const same = (a: string, b: string) => (/^[A-Za-z]:/.test(h) ? a.toLowerCase() === b.toLowerCase() : a === b);
  if (same(d, h)) return "~";
  return same(d.slice(0, h.length), h) && d[h.length] === "/" ? `~${d.slice(h.length)}` : d;
}

// ── Tabs and panes (decision 0167): the moves `tabs.ts` makes on its signals, pure, so node checks them ──────────

/** A sub-tab of an extension pane (decision 0184 §3). `dirty`: unsaved changes, the strip's dot. */
export interface Item {
  id: string;
  title: string;
  icon?: string;
  dirty?: boolean;
  props?: Record<string, unknown>;
}
/** The session an extension's pane or a view's tab is on (decision 0219): its calls and its `focused()` are this one's. Never saved. */
export interface Owner {
  /** Its name; "": none, so this computer. */
  session: string;
  machine: string;
  /** What the machine's name stood for (`tabs.ts`' `atOf`): added again with another address, it is another computer. None: not known yet. */
  at?: string;
  /** Deleted, or no longer on that machine: a later session of the name is another one. */
  gone?: true;
}
export interface Pane {
  id: string;
  /** The session it shows; an extension pane has a key of its own here (`pane:<id>`), so every move treats it as any pane. */
  session: string;
  /** An extension pane's title (`setPaneIn`; a web page's title), once given: its tab's name. Never saved. */
  title?: string;
  /** An extension pane's kind, `<ext>:<pane>` (decision 0184 §2); a web page is `browser:page` (§9). None for a terminal. */
  kind?: string;
  /** An extension pane's items, in strip order (§3). */
  items?: Item[];
  /** The item shown. */
  item?: string;
  /** What the pane's view says it is (saved after the kind, as `"<kind> <state>"`). */
  state?: string;
  icon?: string;
  badge?: string;
  /** An extension pane's session; none: restored, and which one is not known (`bindIn`). */
  owner?: Owner;
}
/** Both on one computer, as far as is known. */
export const sameMachine = (a: Owner, b: Owner) => a.machine === b.machine && (a.at === undefined || b.at === undefined || a.at === b.at);
/** What a pane shows: its extension's kind, or `terminal`. */
export const paneKind = (p: Pane): string => p.kind ?? "terminal";
export const isExt = (p: Pane) => p.kind !== undefined;
/** A saved extension pane: `<ext>:<pane>`, then a space and its state (the state may hold spaces). */
const EXT_KIND = /^([a-z0-9][a-z0-9-]*:[a-z0-9][a-z0-9-]*)(?: (.*))?$/;
export interface DeskTab {
  id: string;
  name?: string;
  split: "row" | "column";
  panes: Pane[];
  /** A view's tab (a view placed `tab`): its key and title; never in a group; saved as `[[tabs]] view`. */
  view?: { key: string; title: string; owner?: Owner };
  /** The folder it shows under (decision 0179) when nothing in it says one: a view's tab, or extension panes alone. */
  folder?: string;
}
/** What is open: the tabs, the one in front, the pane with the keys. */
export interface Lay {
  tabs: DeskTab[];
  shown: string | null;
  focus: string | null;
}
/** `[[tabs]]` as config-ade.toml writes it. */
export interface SavedTab {
  name?: string;
  split?: "row" | "column";
  panes?: string[];
  shown?: boolean;
  /** An old file tab (before decision 0184): read as a Files pane holding it, never written. */
  file?: string;
  /** A view's tab: the view's key, `<ext>:<view>`; no panes then. */
  view?: string;
  from?: string;
  folder?: string;
  /** An extension pane's items by kind (`[tabs.items]`), and the shown one (`[tabs.item]`); omitted when empty. */
  items?: Record<string, string[]>;
  item?: Record<string, string>;
}
export type Edge = "left" | "right" | "top" | "bottom";
/** A tab holds this many panes at most. */
export const MAX_PANES = 3;

/** A tab that shows a view, not panes. */
export const paneless = (t: DeskTab) => !!t.view;
/** The view a paneless tab shows. */
export const viewKeyOf = (t: DeskTab | undefined): string | undefined => t?.view?.key;
/** The tab holding `pane`. */
export const tabWith = (l: Lay, pane: string | null) => l.tabs.find((t) => t.panes.some((p) => p.id === pane));
/** Where `session` shows: its tab and its pane. */
export function whereIn(l: Lay, session: string): { tab: string; pane: string } | null {
  for (const t of l.tabs) for (const p of t.panes) if (p.session === session) return { tab: t.id, pane: p.id };
  return null;
}
/** The Browser extension's pane (decision 0184 §9); its state is the address it is at. */
export const WEB_PAGE = "browser:page";
/** A saved pane that is a bare address (before decision 0184): `http(s)://…`, or a file or folder of this computer (an absolute path, `~/…`, `file://…`). Read as a `browser:page` pane at that address. */
export const isAddress = (s: string) => /^https?:\/\//i.test(s) || /^(file:\/\/|~([\\/]|$)|\/|[a-z]:[\\/])/i.test(s.trim());
/** A pane's name: an extension pane's title (else its kind), or its session's. */
export const paneName = (p: Pane) => (isExt(p) ? p.title || p.kind! : p.session);
/** A tab's name: its own, else "first +N" for a group, else its session's or file's. */
export function tabName(t: DeskTab): string {
  if (t.name) return t.name;
  if (t.view) return t.view.title;
  return t.panes.length > 1 ? `${paneName(t.panes[0])} +${t.panes.length - 1}` : t.panes[0] ? paneName(t.panes[0]) : "";
}

/** The shown tab and the focused pane made valid after a move; `was` says where they were. */
function settle(l: Lay, was: Lay): Lay {
  let tabs = l.tabs.filter((t) => paneless(t) || t.panes.length > 0);
  tabs = tabs.map((t) => (t.panes.length < 2 && t.split !== "row" ? { ...t, split: "row" } : t));
  let shown = l.shown;
  if (!tabs.some((t) => t.id === shown)) {
    const at = was.tabs.findIndex((t) => t.id === shown);
    shown = tabs[Math.min(Math.max(0, at), tabs.length - 1)]?.id ?? null;
  }
  const front = tabs.find((t) => t.id === shown);
  let focus = l.focus;
  if (!front || !front.panes.some((p) => p.id === focus)) {
    const old = was.tabs.find((t) => t.id === shown)?.panes.findIndex((p) => p.id === focus) ?? -1;
    focus = front?.panes[Math.min(Math.max(0, old), front.panes.length - 1)]?.id ?? null;
  }
  return { tabs, shown, focus };
}
/** Every pane showing one of `sessions` taken out (a session shows in one pane at a time); emptied tabs go. */
function lift(l: Lay, sessions: string[]): Lay {
  return { ...l, tabs: l.tabs.map((t) => ({ ...t, panes: t.panes.filter((p) => !sessions.includes(p.session)) })).filter((t) => paneless(t) || t.panes.length > 0) };
}
const paneFor = (l: Lay, session: string, fresh: () => string): Pane => {
  const w = whereIn(l, session);
  return w ? { id: w.pane, session } : { id: fresh(), session };
};
const full = (name: string) => `A tab holds ${MAX_PANES} panes at most: close one, or open ${name} in its own tab.`;
const oneWay = (t: DeskTab) => `A group is one ${t.split}: split it ${t.split === "row" ? "right" : "down"}, or move a pane to a new tab first.`;

/** `session` in its own new tab, or the tab that has it shown. */
export function openIn(l: Lay, session: string, fresh: () => string): Lay {
  const w = whereIn(l, session);
  if (w) return { ...l, shown: w.tab, focus: w.pane };
  const pane = { id: fresh(), session };
  const tab: DeskTab = { id: fresh(), split: "row", panes: [pane] };
  return { tabs: [...l.tabs, tab], shown: tab.id, focus: pane.id };
}
/** `session` in a new pane after `pane`, the tab's way `dir`; moved there when it shows elsewhere. A string: why not. */
export function splitIn(l: Lay, pane: string, dir: "row" | "column", session: string, fresh: () => string, after = true): Lay | string {
  const t = tabWith(l, pane);
  if (!t) return l;
  const at = t.panes.find((p) => p.id === pane)!;
  if (at.session === session) return l;
  const moved = paneFor(l, session, fresh);
  const base = lift(l, [session]);
  const into = base.tabs.find((x) => x.id === t.id)!;
  if (into.panes.length >= MAX_PANES) return full(session);
  if (into.panes.length > 1 && into.split !== dir) return oneWay(into);
  const i = into.panes.findIndex((p) => p.id === pane) + (after ? 1 : 0);
  const panes = [...into.panes.slice(0, i), moved, ...into.panes.slice(i)];
  return settle({ tabs: base.tabs.map((x) => (x.id === t.id ? { ...x, split: dir, panes } : x)), shown: t.id, focus: moved.id }, l);
}
/** `p` in its own new tab, shown and focused. */
const tabFor = (l: Lay, p: Pane, tabId: string): Lay => {
  const tab: DeskTab = { id: tabId, split: "row", panes: [p] };
  return { tabs: [...l.tabs, tab], shown: tab.id, focus: p.id };
};
/** `p` right of `pane` in its tab (the n + 1 rule, decision 0178); a tab of its own when that tab is full, is one column, or `pane` is in none. */
function rightOf(l: Lay, pane: string | null, p: Pane, tabId: () => string): Lay {
  const t = tabWith(l, pane);
  if (!t || t.panes.length >= MAX_PANES || (t.panes.length > 1 && t.split !== "row")) return tabFor(l, p, tabId());
  const i = t.panes.findIndex((x) => x.id === pane) + 1;
  const panes = [...t.panes.slice(0, i), p, ...t.panes.slice(i)];
  return { tabs: l.tabs.map((x) => (x.id === t.id ? { ...x, split: "row", panes } : x)), shown: t.id, focus: p.id };
}
/** `session` beside the focused pane; its own tab when nothing (or a file) is focused. */
export function besideIn(l: Lay, session: string, fresh: () => string): Lay | string {
  const t = tabWith(l, l.focus);
  if (!t || paneless(t)) return openIn(l, session, fresh);
  return splitIn(l, l.focus!, t.panes.length > 1 ? t.split : "row", session, fresh);
}
/** `pane` shows `session`; the pane that showed it takes this pane's session. */
export function swapIn(l: Lay, pane: string, session: string): Lay {
  const t = tabWith(l, pane);
  const old = t?.panes.find((p) => p.id === pane)?.session;
  if (!t || old === undefined || old === session) return l;
  const w = whereIn(l, session);
  const tabs = l.tabs.map((x) => ({ ...x, panes: x.panes.map((p) => (p.id === pane ? { ...p, session } : w && p.id === w.pane ? { ...p, session: old } : p)) }));
  return { tabs, shown: t.id, focus: pane };
}
/** The pane goes; its tab with its last pane. The session is not stopped (nothing here stops one). */
export function closePaneIn(l: Lay, pane: string): Lay {
  return settle({ ...l, tabs: l.tabs.map((t) => ({ ...t, panes: t.panes.filter((p) => p.id !== pane) })) }, l);
}
export const closeTabIn = (l: Lay, tab: string): Lay => settle({ ...l, tabs: l.tabs.filter((t) => t.id !== tab) }, l);
export const closeOthersIn = (l: Lay, tab: string): Lay => settle({ ...l, tabs: l.tabs.filter((t) => t.id === tab), shown: tab }, l);
export function closeRightIn(l: Lay, tab: string): Lay {
  const i = l.tabs.findIndex((t) => t.id === tab);
  return i < 0 ? l : settle({ ...l, tabs: l.tabs.slice(0, i + 1), shown: l.tabs.slice(0, i + 1).some((t) => t.id === l.shown) ? l.shown : tab }, l);
}
/** The pane out of its group, into a new tab right of it. */
export function toNewTabIn(l: Lay, pane: string, fresh: () => string): Lay {
  const t = tabWith(l, pane);
  if (!t) return l;
  if (t.panes.length < 2) return { ...l, shown: t.id, focus: pane };
  const p = t.panes.find((x) => x.id === pane)!;
  const tab: DeskTab = { id: fresh(), split: "row", panes: [p] };
  const i = l.tabs.indexOf(t);
  const rest = { ...t, panes: t.panes.filter((x) => x.id !== pane) };
  return settle({ tabs: [...l.tabs.slice(0, i), rest, tab, ...l.tabs.slice(i + 1)], shown: tab.id, focus: pane }, l);
}
/** A tab (its panes) or a session dropped on `pane`'s edge: they join its tab on that side. */
export function dropIn(l: Lay, what: { tab: string } | { session: string }, pane: string, edge: Edge, fresh: () => string): Lay | string {
  const t = tabWith(l, pane);
  if (!t) return l;
  const dir = edge === "left" || edge === "right" ? "row" : "column";
  const after = edge === "right" || edge === "bottom";
  if ("session" in what) return splitIn(l, pane, dir, what.session, fresh, after);
  const src = l.tabs.find((x) => x.id === what.tab);
  if (!src || src.id === t.id) return l;
  if (paneless(src)) return "A view tab is never in a group: drop a session's tab instead.";
  if (t.panes.length + src.panes.length > MAX_PANES) return full(tabName(src));
  if (t.panes.length > 1 && t.split !== dir) return oneWay(t);
  const base = { ...l, tabs: l.tabs.filter((x) => x.id !== src.id) };
  const into = base.tabs.find((x) => x.id === t.id)!;
  const i = into.panes.findIndex((p) => p.id === pane) + (after ? 1 : 0);
  const panes = [...into.panes.slice(0, i), ...src.panes, ...into.panes.slice(i)];
  return settle({ tabs: base.tabs.map((x) => (x.id === t.id ? { ...x, split: dir, panes } : x)), shown: t.id, focus: src.panes[0].id }, l);
}
/** A tab moved to stand before `before` (null: last). */
export function reorderIn(l: Lay, tab: string, before: string | null): Lay {
  const t = l.tabs.find((x) => x.id === tab);
  if (!t || tab === before) return l;
  const rest = l.tabs.filter((x) => x.id !== tab);
  const i = before === null ? rest.length : rest.findIndex((x) => x.id === before);
  return { ...l, tabs: [...rest.slice(0, i < 0 ? rest.length : i), t, ...rest.slice(i < 0 ? rest.length : i)] };
}
export const renameIn = (l: Lay, tab: string, name: string): Lay => ({ ...l, tabs: l.tabs.map((t) => (t.id === tab ? { ...t, name: name.trim() || undefined } : t)) });
/** A view in its own tab, or the tab that has it shown (one per view). */
export function viewIn(l: Lay, key: string, title: string, fresh: () => string): Lay {
  const had = l.tabs.find((t) => t.view?.key === key);
  if (had) return { ...l, shown: had.id, focus: null };
  const tab: DeskTab = { id: fresh(), split: "row", panes: [], view: { key, title } };
  return { tabs: [...l.tabs, tab], shown: tab.id, focus: null };
}
// ── Extension panes (decision 0184 §3, §5): the moves a view asks for; the host draws and saves them ───────────

/** `openPaneIn`'s options (decision 0184 §5). */
export interface PaneOpts {
  /** `beside` (default): right of `of`, else the focused pane, by the n + 1 rule; `tab`: a tab of its own. */
  where?: "beside" | "tab";
  /** The pane to sit beside (a pane id). */
  of?: string;
  /** At most one of the kind in the shown tab (`tab`), or in the tabs of the shown one's folder (`folder`): that one is focused. */
  once?: "tab" | "folder";
  state?: string;
  /** The pane holds items (sub-tabs): it starts with none. */
  items?: boolean;
  title?: string;
  icon?: string;
  /** The session it is opened on: `once` finds a pane on the same machine only (or `of` itself). */
  owner?: Owner;
}
/** A new extension pane: its session is `pane:<id>`, its tab (when it gets one) `<id>/tab`; `id` is unique in the layout. */
const extPane = (id: string, kind: string, o: PaneOpts): Pane => ({
  id,
  session: `pane:${id}`,
  kind,
  ...(o.state !== undefined ? { state: o.state } : {}),
  ...(o.items ? { items: [] } : {}),
  ...(o.title !== undefined ? { title: o.title } : {}),
  ...(o.icon !== undefined ? { icon: o.icon } : {}),
  ...(o.owner ? { owner: o.owner } : {}),
});
const paneIn = (l: Lay, pane: string) => l.tabs.flatMap((t) => t.panes).find((p) => p.id === pane);
const mapPane = (l: Lay, pane: string, f: (p: Pane) => Pane): Lay => ({ ...l, tabs: l.tabs.map((t) => (t.panes.some((p) => p.id === pane) ? { ...t, panes: t.panes.map((p) => (p.id === pane ? f(p) : p)) } : t)) });

/** An extension pane of `kind` (decision 0184 §5): the one already there (`once`), else a new one beside `of` or in its own tab. `passed`: a tab `once` does not look in (a place's). Returns the pane's id. */
export function openPaneIn(l: Lay, kind: string, o: PaneOpts, id: string, folderOf: (t: DeskTab) => string | undefined = (t) => t.folder, passed: (t: DeskTab) => boolean = () => false): { lay: Lay; pane: string } {
  const front = l.tabs.find((t) => t.id === l.shown);
  const fits = (p: Pane) => paneKind(p) === kind && (!o.owner || p.id === o.of || (!!p.owner && sameMachine(p.owner, o.owner)));
  if (front && o.once === "tab" && !passed(front)) {
    const had = front.panes.find(fits);
    if (had) return { lay: { ...l, focus: had.id }, pane: had.id };
  }
  // A tab with no folder is in none: `once: "folder"` needs a folder to match, else it opens as `beside`.
  const f = front ? folderOf(front) : undefined;
  if (front && o.once === "folder" && f !== undefined) {
    for (const t of [front, ...l.tabs]) {
      const had = folderOf(t) === f && !passed(t) ? t.panes.find(fits) : undefined;
      if (had) return { lay: { ...l, shown: t.id, focus: had.id }, pane: had.id };
    }
  }
  const p = extPane(id, kind, o);
  if (o.where === "tab") return { lay: tabFor(l, p, `${id}/tab`), pane: p.id };
  return { lay: rightOf(l, o.of ?? l.focus, p, () => `${id}/tab`), pane: p.id };
}
/** A sub-tab opened in an extension pane (decision 0184 §3): the pane is opened if needed; an item it already has is shown, its title, icon and props updated. */
export function openItemIn(l: Lay, kind: string, item: Item, o: PaneOpts, id: string, folderOf?: (t: DeskTab) => string | undefined, passed?: (t: DeskTab) => boolean): { lay: Lay; pane: string } {
  const r = openPaneIn(l, kind, { ...o, items: true }, id, folderOf, passed);
  const had = paneIn(r.lay, r.pane)?.items?.some((i) => i.id === item.id);
  const lay = had ? updateItemIn(r.lay, r.pane, item.id, { title: item.title, icon: item.icon, props: item.props }) : mapPane(r.lay, r.pane, (p) => ({ ...p, items: [...(p.items ?? []), item] }));
  return { lay: showItemIn(lay, r.pane, item.id), pane: r.pane };
}
/** The item shown in `pane`: its tab comes to the front and the pane has the keys. An item the pane does not hold: no change. */
export function showItemIn(l: Lay, pane: string, item: string): Lay {
  const t = tabWith(l, pane);
  if (!t || !paneIn(l, pane)?.items?.some((i) => i.id === item)) return l;
  return { ...mapPane(l, pane, (p) => ({ ...p, item })), shown: t.id, focus: pane };
}
/** The item patched; its id stays. */
export const updateItemIn = (l: Lay, pane: string, item: string, patch: Partial<Omit<Item, "id">>): Lay =>
  mapPane(l, pane, (p) => ({ ...p, items: p.items?.map((i) => (i.id === item ? { ...i, ...patch } : i)) }));
/** The item closed. The shown one hands over to its right neighbour, else its left; the last one closed closes the pane (as `closePaneIn`), or leaves it empty (`stays`: a place's page). */
export function closeItemIn(l: Lay, pane: string, item: string, stays = false): Lay {
  const p = paneIn(l, pane);
  const i = p?.items?.findIndex((x) => x.id === item) ?? -1;
  if (!p?.items || i < 0) return l;
  const left = p.items.filter((x) => x.id !== item);
  if (!left.length) return stays ? mapPane(l, pane, (x) => ({ ...x, items: [], item: undefined })) : closePaneIn(l, pane);
  // After the removal the right neighbour sits at `i`; at the end, the last one left is the left neighbour.
  const next = p.item === item ? left[Math.min(i, left.length - 1)].id : p.item;
  return mapPane(l, pane, (x) => ({ ...x, items: left, item: next }));
}
/** What a view says its pane is: title, icon, badge or state. */
export const setPaneIn = (l: Lay, pane: string, patch: { title?: string; icon?: string; badge?: string; state?: string }): Lay => mapPane(l, pane, (p) => ({ ...p, ...patch }));
/** The panes of a kind (`terminal`, `<ext>:<pane>`), in one tab or in all. */
export const findPanesIn = (l: Lay, q: { kind?: string; tab?: string }): Pane[] =>
  l.tabs.filter((t) => q.tab === undefined || t.id === q.tab).flatMap((t) => t.panes).filter((p) => q.kind === undefined || paneKind(p) === q.kind);

/** `pane` moved to the end of `tab` (the tab's way); its old tab goes with its last pane. A string: why not. */
export function movePaneIn(l: Lay, pane: string, tab: string): Lay | string {
  const from = tabWith(l, pane);
  const to = l.tabs.find((t) => t.id === tab);
  if (!from) return `No pane ${pane}: pass an id from panes()`;
  if (!to) return `No tab ${tab}: pass an id from tabs()`;
  if (from.id === to.id) return { ...l, shown: to.id, focus: pane };
  if (paneless(to)) return "A view tab holds no panes: move the pane to a tab of panes.";
  const p = from.panes.find((x) => x.id === pane)!;
  if (to.panes.length >= MAX_PANES) return full(paneName(p));
  const tabs = l.tabs.map((t) => (t.id === from.id ? { ...t, panes: t.panes.filter((x) => x.id !== pane) } : t.id === to.id ? { ...t, panes: [...t.panes, p] } : t));
  return settle({ tabs, shown: to.id, focus: pane }, l);
}

// ── Places (`[[folders]] view`): a folder an extension fills ─────────────────────────────────────────────────────

/** What the moves read of a `[[folders]]` row. */
export interface FolderRow {
  name: string;
  /** The pane kind that fills it: the folder is a place. */
  view?: string;
  workspace?: boolean;
}
/** `folder`'s page of `kind`, in a tab of its own: what is in front stays in front. */
export const placeIn = (l: Lay, folder: string, kind: string, o: PaneOpts, id: string): Lay => ({ ...l, tabs: [...l.tabs, { id: `${id}/tab`, split: "row", panes: [extPane(id, kind, o)], folder }] });
/**
 * The rule of a place, on a layout whatever made it: it holds one tab with one pane of its kind. `places`: each place's
 * kind, by its name. Its page moved, closed or merged elsewhere comes back; what else is in it leaves for a tab of its
 * own in `home` (a folder of sessions), in front when the move put it there. A place never opened has no tab and gets
 * none. Nothing to mend: `next` itself.
 */
export function keepPlaces(was: Lay, next: Lay, places: ReadonlyMap<string, string>, home: string | null, fresh: () => string): Lay {
  let { tabs, shown, focus } = next;
  const away = ({ folder: _, ...t }: DeskTab): DeskTab => (home !== null && t.panes.every(isExt) ? { ...t, folder: home } : t);
  for (const [name, kind] of places) {
    const page = (t: DeskTab) => t.panes.find((p) => p.kind === kind);
    const at = was.tabs.findIndex((t) => t.folder === name && page(t));
    const old = was.tabs[at];
    const own = old && page(old)!.id;
    const mine = tabs.filter((t) => t.folder === name);
    // Its own page wherever the move put it, else the first of its kind in it (a file read again), else its page as it was.
    const from = tabs.find((t) => t.panes.some((p) => p.id === own)) ?? mine.find(page);
    const kept = from?.panes.find((p) => p.id === own) ?? (from && page(from)) ?? (old && page(old));
    if (!kept) {
      if (mine.length) tabs = tabs.map((t) => (t.folder === name ? away(t) : t));
      continue;
    }
    if (mine.length === 1 && from === mine[0] && from.panes.length === 1) continue;
    const inPlace = from?.folder === name;
    const place: DeskTab = { id: inPlace ? from.id : (old?.id ?? fresh()), split: "row", panes: [kept], folder: name };
    if (!from && was.shown === place.id) (shown = place.id), (focus = kept.id);
    tabs = tabs.flatMap((t) => {
      const rest = t === from ? t.panes.filter((p) => p !== kept) : t.panes;
      if (t === from && inPlace) return [place, ...(rest.length ? [away({ ...t, id: fresh(), panes: rest })] : [])];
      if (t === from && !rest.length) return [];
      return [t.folder === name ? away(t) : t === from ? { ...t, panes: rest } : t];
    });
    if (!inPlace) tabs = [...tabs.slice(0, Math.max(0, at)), place, ...tabs.slice(Math.max(0, at))];
  }
  if (tabs === next.tabs) return next;
  // The pane with the keys may have left its tab: the one it is in now is shown.
  const holder = tabs.find((t) => t.panes.some((p) => p.id === focus));
  return settle({ tabs, shown: holder?.id ?? shown, focus }, next);
}
/** The folder renamed between two lists: the same rows, one name changed. */
export function renamedIn(before: readonly FolderRow[], after: readonly FolderRow[]): [was: string, now: string] | undefined {
  const at = before.length === after.length ? before.flatMap((f, i) => (f.name === after[i].name ? [] : [i])) : [];
  return at.length === 1 && before[at[0]].view === after[at[0]].view ? [before[at[0]].name, after[at[0]].name] : undefined;
}
/**
 * The folders' rows changed: a renamed folder's tabs take its name, and a place's row that went takes its tab along. A
 * repository's list over the person's, or away again, renamed and deleted nothing. No change: `l` itself.
 */
export function followFolders(l: Lay, before: readonly FolderRow[], after: readonly FolderRow[]): Lay {
  if (before.some((f) => f.workspace) !== after.some((f) => f.workspace)) return l;
  const moved = renamedIn(before, after);
  const gone = before.filter((f) => f.view && f.name !== moved?.[0] && !after.some((x) => x.name === f.name)).map((f) => f.name);
  if (!l.tabs.some((t) => t.folder && (t.folder === moved?.[0] || gone.includes(t.folder)))) return l;
  const tabs = l.tabs.filter((t) => !t.folder || !gone.includes(t.folder)).map((t) => (moved && t.folder === moved[0] ? { ...t, folder: moved[1] } : t));
  return settle({ ...l, tabs }, l);
}

// ── What views read of the desk (decision 0184 §4), the copies the host runs, `[action] when` (§7) ────────────

/** The key of an extension pane's running copy (plan 63's wire): `<ext>:<pane>@<paneId>`. */
export const copyKey = (p: Pane) => `${p.kind}@${p.id}`;
/** One entry of the `panes` post: every open extension pane of every tab. */
export interface Copy {
  key: string;
  ext: string;
  pane: string;
  id: string;
  /** Its folder is a place: the host lends it no session's folder and no session's machine. */
  place?: true;
}
/** `viewers`: the other kinds that draw an item of a pane (decision 0212), each a copy more in it, however many files it draws. */
export const copiesOf = (tabs: DeskTab[], viewers: (p: Pane) => string[] = () => [], inPlace: (t: DeskTab) => boolean = () => false): Copy[] =>
  tabs.flatMap((t) =>
    t.panes.filter(isExt).flatMap((p) =>
      [p.kind!, ...viewers(p)].map((kind) => {
        const [ext, pane] = kind.split(":");
        return { key: copyKey({ ...p, kind }), ext, pane, id: p.id, ...(inPlace(t) ? { place: true as const } : {}) };
      }),
    ),
  );
/** What `when` reads of a pane: its session runs, an agent runs in it, its folder is a repository. */
export interface Facts {
  running: boolean;
  agent: boolean;
  repo: boolean;
}
/** `[action] when` (decision 0184 §7); a word this app does not know is false: a newer extension's button stays away. */
export function whenHolds(when: string | undefined, f: Facts): boolean {
  if (when === undefined || when === "always") return true;
  return when === "session.running" ? f.running : when === "session.agent" ? f.agent : when === "folder.repository" ? f.repo : false;
}
/** The actions on `on` (`pane:terminal`, or a pane kind) whose `when` holds, in the order given. */
export const actionsOn = <A extends { on: string; when?: string }>(all: A[], on: string, f: Facts): A[] => all.filter((a) => a.on === on && whenHolds(a.when, f));
/** What a pane's own copy reads of itself (`props.__pane`). */
export const selfOf = (p: Pane, tab: string, shown: boolean) => ({
  id: p.id,
  tab,
  kind: paneKind(p),
  title: p.title ?? null,
  icon: p.icon ?? null,
  badge: p.badge ?? null,
  state: p.state ?? null,
  items: p.items ?? [],
  item: p.item ?? null,
  shown,
});
/** What the shell knows of a session, for `desk`. */
export interface DeskSession {
  /** Its row's `id`, which stays through a rename: what the `orrery.session.*` actions take. */
  id?: string;
  name: string;
  dir?: string;
  machine?: string;
  folder: string;
  running: boolean;
  agent: string | null;
}
/**
 * The `desk` a view reads (decision 0184 §4): folders, tabs, panes, sessions, and the folder and tab in front. Titles,
 * kinds, ids and items only: never a pane's `state` nor an item's `props` (another extension's content).
 * `folderOf`: each tab's folder, by tab id. A folder has no directory of its own here: its first session's is given.
 * `view`: the pane kind that fills the folder, a place's only.
 */
export function deskOf(d: { lay: Lay; folders: FolderRow[]; folderOf: Record<string, string>; front: string | null; sessions: DeskSession[]; local: string }) {
  const tabs = d.lay.tabs.map((t) => ({ id: t.id, folder: d.folderOf[t.id] ?? null, title: tabName(t), layout: t.panes.length > 1 ? t.split : "one", panes: t.panes.map((p) => p.id), active: t.id === d.lay.shown }));
  const panes = d.lay.tabs.flatMap((t) =>
    t.panes.map((p) => ({
      id: p.id,
      tab: t.id,
      kind: paneKind(p),
      title: paneName(p),
      icon: p.icon ?? null,
      badge: p.badge ?? null,
      session: paneKind(p) === "terminal" ? p.session : null,
      items: (p.items ?? []).map((i) => ({ id: i.id, title: i.title, icon: i.icon ?? null, dirty: !!i.dirty })),
      item: p.item ?? null,
      focused: p.id === d.lay.focus,
    })),
  );
  const folders = d.folders.map(({ name, view }) => {
    const first = d.sessions.find((s) => s.folder === name);
    return { id: name, name, dir: first?.dir ?? "", machine: first?.machine ?? d.local, tabs: tabs.filter((t) => t.folder === name).map((t) => t.id), ...(view ? { view } : {}) };
  });
  // `id` is still the name (views match it to a pane's `session`); `sessionId` is the one that stays.
  const sessions = d.sessions.map((s) => ({ id: s.name, ...(s.id ? { sessionId: s.id } : {}), name: s.name, dir: s.dir ?? "", machine: s.machine ?? d.local, folder: s.folder, running: s.running, agent: s.agent }));
  return { folders, tabs, panes, sessions, folder: d.front, tab: d.lay.shown };
}

/** A session in a list that changed: its row's `id` and name, or its name alone (a list read before ids were known). */
export type Listed = string | { id?: string; name: string };
/** An id the app wrote or the person did (never `n-`, the host's id made from a name: it changes with the name). */
const stays = (id: string | undefined) => !!id && !id.startsWith("n-");
/**
 * The sessions' list changed. A row whose id stays and whose name changed is a rename: its panes follow, however many
 * in one answer. Where no id says (none, or one made from the name), one gone and one new is a rename, as before ids.
 * The rest that are gone: their panes go, and what an extension has open on one is marked `gone`. A row whose id stays is gone when its id is, not its name: another may have
 * taken the name in the same answer.
 */
export function followIn(l: Lay, before: Listed[], after: Listed[]): Lay {
  const row = (x: Listed) => (typeof x === "string" ? { id: undefined, name: x } : x);
  const [was, now] = [before.map(row), after.map(row)];
  const byId = new Map(now.filter((r) => stays(r.id)).map((r) => [r.id!, r.name]));
  const renamed = new Map<string, string>();
  for (const r of was) {
    const to = stays(r.id) ? byId.get(r.id!) : undefined;
    if (to !== undefined && to !== r.name) renamed.set(r.name, to);
  }
  const names = new Set(now.map((r) => r.name));
  const targets = new Set(renamed.values());
  // A list with no ids (read before they were known) still holds a session by its name.
  const loose = new Set(now.filter((r) => !stays(r.id)).map((r) => r.name));
  let gone = was.filter((r) => (stays(r.id) ? !byId.has(r.id!) && !loose.has(r.name) : !names.has(r.name) && !renamed.has(r.name)));
  const had = new Set(was.map((r) => r.name));
  const added = now.filter((r) => !had.has(r.name) && !targets.has(r.name));
  // Both with an id that stays are two sessions: one deleted, one made.
  if (gone.length === 1 && added.length === 1 && !(stays(gone[0].id) && stays(added[0].id))) {
    renamed.set(gone[0].name, added[0].name);
    gone = [];
  }
  if (!renamed.size && !gone.length) return l;
  // The gone ones' panes first, by their old names: a renamed session may hold one of those names after.
  const kept = gone.length ? lift(l, gone.map((r) => r.name)) : l;
  const lost = new Set(gone.map((r) => r.name));
  const on = <T extends { owner?: Owner }>(x: T): T => {
    const o = x.owner;
    if (!o || o.gone) return x;
    const to = renamed.get(o.session);
    return to !== undefined ? { ...x, owner: { ...o, session: to } } : lost.has(o.session) ? { ...x, owner: { ...o, gone: true } } : x;
  };
  /** Its title ends with its session's name (`viewOnSession`). */
  const named = (v: NonNullable<DeskTab["view"]>) => {
    const [was, to] = [v.owner?.session, on(v)];
    return was && to.owner!.session !== was && v.title.endsWith(` · ${was}`) ? { ...to, title: v.title.slice(0, -was.length) + to.owner!.session } : to;
  };
  // One pass: two sessions that take each other's name both keep their pane.
  const tabs = kept.tabs.map((t) => ({ ...t, ...(t.view ? { view: named(t.view) } : {}), panes: t.panes.map((p) => (renamed.has(p.session) ? { ...p, session: renamed.get(p.session)! } : on(p))) }));
  return gone.length ? settle({ ...kept, tabs }, l) : { ...l, tabs };
}
/** Marks `gone` what is on a session that is not on its machine any more. `ownerOf`: a session with its machine now; none: there is no such session. */
export function goneIn(l: Lay, ownerOf: (session: string) => Owner | undefined): Lay {
  const off = (o: Owner | undefined) => {
    const is = o?.session && !o.gone ? ownerOf(o.session) : o;
    return !!o && (!is || !sameMachine(o, is));
  };
  if (!l.tabs.some((t) => off(t.view?.owner) || t.panes.some((p) => off(p.owner)))) return l;
  const mark = <T extends { owner?: Owner }>(x: T): T => (off(x.owner) ? { ...x, owner: { ...x.owner!, gone: true } } : x);
  return { ...l, tabs: l.tabs.map((t) => ({ ...t, ...(t.view ? { view: mark(t.view) } : {}), panes: t.panes.map(mark) })) };
}
/** Each owner told what its machine's name stands for (`atOf`), once that is known. No change: `l` itself. */
export function noteIn(l: Lay, atOf: (machine: string) => string | undefined): Lay {
  let noted = false;
  const note = <T extends { owner?: Owner }>(x: T): T => {
    const o = x.owner;
    const at = o?.session && !o.gone && o.at === undefined ? atOf(o.machine) : undefined;
    if (at === undefined) return x;
    noted = true;
    return { ...x, owner: { ...o!, at } };
  };
  const tabs = l.tabs.map((t) => ({ ...t, ...(t.view ? { view: note(t.view) } : {}), panes: t.panes.map(note) }));
  return noted ? { ...l, tabs } : l;
}
/**
 * The extension panes with no session take the first one in their tab: a restored pane any, one that is known to have been
 * on a machine only one there. With none in its tab a restored pane takes what `alone` says (undefined: it cannot be
 * known). `skip`: a tab whose page is beside no session. No change: `l` itself.
 */
export function bindIn(l: Lay, skip: (t: DeskTab) => boolean, alone: (t: DeskTab) => Owner | undefined, ownerOf: (session: string) => Owner | undefined): Lay {
  let bound = false;
  const tabs = l.tabs.map((t) => {
    if (skip(t)) return t;
    const here = t.panes.flatMap((p) => {
      const o = isExt(p) ? undefined : ownerOf(p.session);
      return o ? [o] : [];
    });
    const panes = t.panes.map((p) => {
      const was = p.owner;
      if (!isExt(p) || (was?.session && !was.gone)) return p;
      const owner = here.find((o) => !was || sameMachine(o, was)) ?? (was ? undefined : alone(t));
      if (!owner) return p;
      bound = true;
      return { ...p, owner };
    });
    return { ...t, panes };
  });
  return bound ? { ...l, tabs } : l;
}
/**
 * `[[tabs]]` read: a pane whose session is gone dropped (`known` null: all kept), at most three, one shown. A view's tab
 * (`view = "<ext>:<view>"`) comes back titled from `views` (the installed views); one no longer installed is left out and
 * said in `dropped`, a line each. `views` null or absent: every view tab kept, titled by its key until the list is known.
 */
export function fromSaved(list: SavedTab[], known: string[] | null, fresh: () => string, fronts?: string[], views?: { key: string; title: string }[] | null, dropped?: string[]): Lay {
  const tabs: DeskTab[] = [];
  let shown: string | null = null;
  const seen = new Set<string>();
  const viewKeys = new Set<string>();
  for (const s of list) {
    const id = fresh();
    const at = tabs.length;
    if (s.view) {
      const v = views ? views.find((x) => x.key === s.view) : { key: s.view, title: s.view };
      if (!v) dropped?.push(`The ${s.view} view's tab was not restored: its extension is not installed. Install it again to open the view.`);
      // One tab per view, as viewIn keeps it.
      else if (!viewKeys.has(v.key)) {
        viewKeys.add(v.key);
        tabs.push({ id, split: "row", panes: [], view: { key: v.key, title: v.title } });
      }
    } else if (s.file) {
      // An old file tab (before decision 0184): a Files pane holding the file, as the Files extension opens one now.
      const pid = fresh();
      tabs.push({ id, split: "row", panes: [{ id: pid, session: `pane:${pid}`, kind: FILES_PANE, items: [{ id: s.file, title: s.file.split(/[\\/]/).pop() || s.file }], item: s.file }] });
    } else {
      // A bare address (saved before decision 0184) is a `browser:page` pane at that address (two may show the same one);
      // a `file:///…` one is served again when it shows (decision 0181). The rest are sessions.
      const web = isAddress;
      // An extension pane (decision 0184 §8): `<ext>:<pane>` that is no known session.
      const ext = (n: string) => {
        const m = EXT_KIND.exec(n);
        return m && !known?.includes(m[1]) ? m : null;
      };
      const names = (s.panes ?? []).filter((n) => web(n) || ext(n) || ((!known || known.includes(n)) && !seen.has(n))).slice(0, MAX_PANES);
      if (!names.length) continue;
      names.forEach((n) => web(n) || ext(n) || seen.add(n));
      const paneOf = (n: string): Pane => {
        const pid = fresh();
        if (web(n)) return { id: pid, session: `pane:${pid}`, kind: WEB_PAGE, state: n };
        const m = ext(n);
        if (!m) return { id: pid, session: n };
        const kind = m[1];
        const ids = s.items?.[kind] ?? [];
        // The shown item is the saved one when it is still there, else the first.
        const want = s.item?.[kind];
        const item = want !== undefined && ids.includes(want) ? want : ids[0];
        const items = ids.map((i) => ({ id: i, title: i.split(/[\\/]/).pop() || i }));
        return { id: pid, session: `pane:${pid}`, kind, items, ...(m[2] ? { state: m[2] } : {}), ...(item !== undefined ? { item } : {}) };
      };
      tabs.push({ id, ...(s.name ? { name: s.name } : {}), split: s.split === "column" && names.length > 1 ? "column" : "row", panes: names.map(paneOf) });
    }
    if (tabs.length === at) continue;
    if (s.folder) tabs[at] = { ...tabs[at], folder: s.folder };
    // Each folder keeps the tab it last showed (decision 0179): every such row says `shown`; the first is in front until the folder in front is known.
    if (s.shown) fronts?.push(id);
    if (s.shown && !shown) shown = id;
  }
  const l: Lay = { tabs, shown: shown ?? tabs[0]?.id ?? null, focus: null };
  return settle(l, l);
}
/**
 * `[[tabs]]` read again over the open tabs (decision 0200): the file's tabs, each one the open tab that holds the same
 * when there is one (its ids, items and state kept, so nothing in it is loaded or attached again), then the open tabs the
 * file lacks. A pane's session that is not in `known` (the file's and the running ones) goes. `ids`: the file's tab ids by
 * what they became.
 */
export function rereadIn(open: Lay, file: Lay, known: string[]): { lay: Lay; ids: Record<string, string> } {
  // What a tab holds; two views of one kind in two folders are not the same.
  const holds = (t: DeskTab) => (t.view ? t.view.key : [...t.panes.map((p) => p.kind ?? `= ${p.session}`), t.panes.every(isExt) ? (t.folder ?? "") : ""].join("\n"));
  const row = (t: DeskTab) => JSON.stringify(toSaved({ tabs: [t], shown: null, focus: null }));
  const items = (o: Pane, f: Pane): Pane => {
    const more = (f.items ?? []).filter((i) => !o.items?.some((x) => x.id === i.id));
    return more.length ? { ...o, items: [...(o.items ?? []), ...more], item: o.item ?? f.item } : o;
  };
  const ids: Record<string, string> = {};
  let left = open.tabs;
  const tabs = file.tabs.map((f): DeskTab => {
    const same = left.filter((t) => holds(t) === holds(f));
    const o = same.find((t) => row(t) === row(f)) ?? same[0];
    ids[f.id] = o?.id ?? f.id;
    if (!o) return { ...f, panes: f.panes.map((p) => (isExt(p) ? p : { ...p, id: whereIn(open, p.session)?.pane ?? p.id })) };
    left = left.filter((t) => t !== o);
    return { ...f, id: o.id, panes: f.panes.map((p, i) => items(o.panes[i], p)), ...(o.view ? { view: o.view } : {}) };
  });
  const placed = tabs.flatMap((t) => t.panes.map((p) => p.session));
  const keeps = (p: Pane) => isExt(p) || (known.includes(p.session) && !placed.includes(p.session));
  const all = [...tabs, ...left.map((t) => ({ ...t, panes: t.panes.filter(keeps) })).filter((t) => paneless(t) || t.panes.length > 0)];
  const lay: Lay = { tabs: all, shown: null, focus: open.focus };
  const shown = open.shown === null ? (file.shown && ids[file.shown]) || null : all.some((t) => t.id === open.shown) ? open.shown : (tabWith(lay, open.focus)?.id ?? open.shown);
  return { lay: settle({ ...lay, shown }, open), ids };
}
/** A tab's extension panes' items and shown items, by kind. */
function itemsSaved(t: DeskTab): Pick<SavedTab, "items" | "item"> {
  const items: Record<string, string[]> = {};
  const item: Record<string, string> = {};
  for (const p of t.panes) {
    if (p.kind === undefined || !p.items?.length) continue;
    // shortcut: two panes of one kind in one tab share one list and the first one's shown item; key items by pane when a tab may hold two of a kind.
    items[p.kind] = [...new Set([...(items[p.kind] ?? []), ...p.items.map((i) => i.id)])];
    if (p.item !== undefined && item[p.kind] === undefined) item[p.kind] = p.item;
  }
  return { ...(Object.keys(items).length ? { items } : {}), ...(Object.keys(item).length ? { item } : {}) };
}
/** What `[[tabs]]` gets: a view's tab is its key (`view`); an extension pane is its kind and state (a web page: `browser:page <address>`). */
export function toSaved(l: Lay, fronts?: ReadonlySet<string>): SavedTab[] {
  return l.tabs.map((t) => {
    const s: SavedTab = t.view ? { view: t.view.key } :{ ...(t.name ? { name: t.name } : {}), ...(t.panes.length > 1 ? { split: t.split } : {}), panes: t.panes.map((p) => (p.kind !== undefined ? (p.state ? `${p.kind} ${p.state}` : p.kind) : p.session)), ...itemsSaved(t) };
    if (t.folder) s.folder = t.folder;
    if (t.id === l.shown || fronts?.has(t.id)) s.shown = true;
    return s;
  });
}
