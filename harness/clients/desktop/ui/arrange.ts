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
/** The Changes view (the example and its Rust twin): a dialog over the window, never the pane's panel. */
export const isChanges = (v: { ext: string }) => v.ext === "changes" || v.ext === "changes-rs";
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

export function selfCheck(): void {
  const eq = (a: unknown, b: unknown, what: string) => {
    if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
  };
  // A session's buttons: right's order, then left's; `shows` against what the session is.
  const pv = [
    { key: "files:tree", place: "pane.left", shows: "agent" },
    { key: "changes:panel", place: "pane.right", shows: "repository" },
    { key: "review:panel", place: "pane.right", shows: "agent" },
    { key: "notes:panel", place: "pane.right" },
    { key: "perf:bar", place: "footer" },
  ];
  const keysOf = (s: SessionFacts, hidden: string[] = []) => buttonsFor(pv, hidden, s).map((v) => v.key);
  eq(keysOf({ repo: false, agent: false }), ["notes:panel"], "a plain shell: only always");
  eq(keysOf({ repo: true, agent: false }), ["changes:panel", "notes:panel"], "a repository");
  eq(keysOf({ repo: true, agent: true }), ["changes:panel", "review:panel", "notes:panel", "files:tree"], "an agent in a repository");
  eq(keysOf({ repo: true, agent: true }, ["review:panel"]), ["changes:panel", "notes:panel", "files:tree"], "hidden stays out");
  const tv = [...pv, { key: "git-graph:graph", place: "tab", shows: "repository" }, { key: "search:tab", place: "tab" }];
  eq(tabViewsFor(tv, [], { repo: true, agent: false }).map((v) => v.key), ["git-graph:graph", "search:tab"], "a repository: its tab views");
  eq(tabViewsFor(tv, ["search:tab"], { repo: false, agent: false }).map((v) => v.key), [], "a plain folder: no Git graph; hidden out");
  eq(isChanges({ ext: "changes-rs" }) && !isChanges({ ext: "files" }), true, "changes");
  eq(shortDir("C:\\Users\\me", "C:/Users/me"), "~", "home");
  eq(shortDir("c:/users/me/code/x", "C:\\Users\\me\\"), "~/code/x", "under home, any case");
  eq(shortDir("C:/Users/meow", "C:/Users/me"), "C:/Users/meow", "a sibling is not under home");
  eq(shortDir("/srv/x", ""), "/srv/x", "no home known");
  const views = [
    { key: "a", title: "A", place: "pane.right" },
    { key: "t", title: "T", place: "tab" },
    { key: "b", title: "B", place: "pane.right" },
    { key: "c", title: "C", place: "below" },
  ];
  const rows = rowsOf(views, ["c"], { left: ["gone"], right: ["a"], hidden: ["gone"] });
  eq(rows.map((r) => `${r.key}:${spot(r)}:${r.installed}`), ["a:right:true", "b:right:true", "c:hidden:true", "gone:hidden:false"], "rows");
  // Moved: last in its new pane; the file keeps the one not installed.
  const moved = place(rows, "a", "left");
  eq(draft(moved, ["c", "foot"]), { right: ["b"], left: ["gone", "a"], below: ["c"], hidden: ["foot", "c", "gone"] }, "move");
  eq(place(rows, "gone", "right"), rows, "not installed stays");
  // Shown again where it was.
  eq(draft(place(rows, "c", "below")).hidden, ["gone"], "show");
  eq(place(rows, "c", "below").map((r) => r.key), ["a", "b", "c", "gone"], "show in place");
  eq(shift(rows, "b", -1).map((r) => r.key), ["b", "a", "c", "gone"], "left");
  eq(shift(rows, "a", -1), rows, "first stays");
  eq(shift(rows, "a", 1, ["a"]), rows, "only among the row's tabs");
  eq(order(views, moved).map((v) => `${v.key}@${v.place}`), ["b@pane.right", "c@below", "a@pane.left", "t@tab"], "order");
  const rects = [
    { region: "right" as Region, x: 900, y: 44, w: 300, h: 34 },
    { region: "below" as Region, x: 220, y: 600, w: 680, h: 34 },
  ];
  eq(dropAt(rects, 950, 60), "right", "drop right");
  eq(dropAt(rects, 950, 100), null, "drop nowhere");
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
}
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
  /** A view's tab (a view placed `tab`): its key and title; never in a group and never saved. */
  view?: { key: string; title: string };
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
});
const paneIn = (l: Lay, pane: string) => l.tabs.flatMap((t) => t.panes).find((p) => p.id === pane);
const mapPane = (l: Lay, pane: string, f: (p: Pane) => Pane): Lay => ({ ...l, tabs: l.tabs.map((t) => (t.panes.some((p) => p.id === pane) ? { ...t, panes: t.panes.map((p) => (p.id === pane ? f(p) : p)) } : t)) });

/** An extension pane of `kind` (decision 0184 §5): the one already there (`once`), else a new one beside `of` or in its own tab. Returns the pane's id. */
export function openPaneIn(l: Lay, kind: string, o: PaneOpts, id: string, folderOf: (t: DeskTab) => string | undefined = (t) => t.folder): { lay: Lay; pane: string } {
  const front = l.tabs.find((t) => t.id === l.shown);
  if (front && o.once === "tab") {
    const had = front.panes.find((p) => paneKind(p) === kind);
    if (had) return { lay: { ...l, focus: had.id }, pane: had.id };
  }
  // A tab with no folder is in none: `once: "folder"` needs a folder to match, else it opens as `beside`.
  const f = front ? folderOf(front) : undefined;
  if (front && o.once === "folder" && f !== undefined) {
    for (const t of [front, ...l.tabs]) {
      const had = folderOf(t) === f ? t.panes.find((p) => paneKind(p) === kind) : undefined;
      if (had) return { lay: { ...l, shown: t.id, focus: had.id }, pane: had.id };
    }
  }
  const p = extPane(id, kind, o);
  if (o.where === "tab") return { lay: tabFor(l, p, `${id}/tab`), pane: p.id };
  return { lay: rightOf(l, o.of ?? l.focus, p, () => `${id}/tab`), pane: p.id };
}
/** A sub-tab opened in an extension pane (decision 0184 §3): the pane is opened if needed; an item it already has is shown, its title, icon and props updated. */
export function openItemIn(l: Lay, kind: string, item: Item, o: PaneOpts, id: string, folderOf?: (t: DeskTab) => string | undefined): { lay: Lay; pane: string } {
  const r = openPaneIn(l, kind, { ...o, items: true }, id, folderOf);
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
/** The item closed. The shown one hands over to its right neighbour, else its left; the last one closed closes the pane (as `closePaneIn`). */
export function closeItemIn(l: Lay, pane: string, item: string): Lay {
  const p = paneIn(l, pane);
  const i = p?.items?.findIndex((x) => x.id === item) ?? -1;
  if (!p?.items || i < 0) return l;
  const left = p.items.filter((x) => x.id !== item);
  if (!left.length) return closePaneIn(l, pane);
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

// ── What views read of the desk (decision 0184 §4), the copies the host runs, `[action] when` (§7) ────────────

/** The key of an extension pane's running copy (plan 63's wire): `<ext>:<pane>@<paneId>`. */
export const copyKey = (p: Pane) => `${p.kind}@${p.id}`;
/** One entry of the `panes` post: every open extension pane of every tab. */
export interface Copy {
  key: string;
  ext: string;
  pane: string;
  id: string;
}
export const copiesOf = (tabs: DeskTab[]): Copy[] =>
  tabs.flatMap((t) =>
    t.panes.filter(isExt).map((p) => {
      const [ext, pane] = p.kind!.split(":");
      return { key: copyKey(p), ext, pane, id: p.id };
    }),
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
 */
export function deskOf(d: { lay: Lay; folders: string[]; folderOf: Record<string, string>; front: string | null; sessions: DeskSession[]; local: string }) {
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
  const folders = d.folders.map((name) => {
    const first = d.sessions.find((s) => s.folder === name);
    return { id: name, name, dir: first?.dir ?? "", machine: first?.machine ?? d.local, tabs: tabs.filter((t) => t.folder === name).map((t) => t.id) };
  });
  const sessions = d.sessions.map((s) => ({ id: s.name, name: s.name, dir: s.dir ?? "", machine: s.machine ?? d.local, folder: s.folder, running: s.running, agent: s.agent }));
  return { folders, tabs, panes, sessions, folder: d.front, tab: d.lay.shown };
}

/** The desk model, the copies, `when`, and moving a pane: `tabs.test.ts` runs it. */
export function selfCheckDesk(): void {
  const eq = (a: unknown, b: unknown, what: string) => {
    if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
  };
  let n = 0;
  const fresh = () => `k${++n}`;
  const empty: Lay = { tabs: [], shown: null, focus: null };
  const a = openIn(empty, "a", fresh);
  const ed = openItemIn(a, "files:editor", { id: "src/a.ts", title: "a.ts", dirty: true, props: { secret: 1 } }, { once: "tab", state: "rev 2" }, "ed");
  let l = setPaneIn(ed.lay, "ed", { icon: "file", badge: "1" });
  l = openPaneIn(l, "notes:pad", { where: "tab" }, "np").lay;
  const term = l.tabs[0].panes[0].id;
  eq(copiesOf(l.tabs), [{ key: "files:editor@ed", ext: "files", pane: "editor", id: "ed" }, { key: "notes:pad@np", ext: "notes", pane: "pad", id: "np" }], "every extension pane of every tab, terminals out");
  const desk = deskOf({
    lay: l,
    folders: ["/r", "/s"],
    folderOf: { [l.tabs[0].id]: "/r", "np/tab": "/r" },
    front: "/r",
    sessions: [{ name: "a", dir: "/r/x", folder: "/r", running: true, agent: "claude" }],
    local: "this computer",
  });
  eq(desk.folders, [{ id: "/r", name: "/r", dir: "/r/x", machine: "this computer", tabs: [l.tabs[0].id, "np/tab"] }, { id: "/s", name: "/s", dir: "", machine: "this computer", tabs: [] }], "folders: their tabs; a folder's directory is its first session's");
  eq(desk.tabs, [{ id: l.tabs[0].id, folder: "/r", title: "a +1", layout: "row", panes: [term, "ed"], active: false }, { id: "np/tab", folder: "/r", title: "notes:pad", layout: "one", panes: ["np"], active: true }], "tabs: layout, panes, the one in front");
  eq(desk.panes[0], { id: term, tab: l.tabs[0].id, kind: "terminal", title: "a", icon: null, badge: null, session: "a", items: [], item: null, focused: false }, "a terminal pane names its session");
  eq(desk.panes[1], { id: "ed", tab: l.tabs[0].id, kind: "files:editor", title: "files:editor", icon: "file", badge: "1", session: null, items: [{ id: "src/a.ts", title: "a.ts", icon: null, dirty: true }], item: "src/a.ts", focused: false }, "an extension pane: its items without props");
  eq(JSON.stringify(desk).includes("rev 2") || JSON.stringify(desk).includes("secret"), false, "never a pane's state nor an item's props");
  eq([desk.panes[2].focused, desk.folder, desk.tab, desk.sessions[0]], [true, "/r", "np/tab", { id: "a", name: "a", dir: "/r/x", machine: "this computer", folder: "/r", running: true, agent: "claude" }], "the focused pane, the folder and tab in front, the sessions");
  const self = selfOf(l.tabs[0].panes[1], l.tabs[0].id, true);
  eq([self.kind, self.state, self.item, self.items[0].props, self.shown], ["files:editor", "rev 2", "src/a.ts", { secret: 1 }, true], "a copy reads its own state and items with their props");
  // `when` (decision 0184 §7).
  const f = { running: true, agent: false, repo: true };
  eq([undefined, "always", "session.running", "session.agent", "folder.repository", "moon.full"].map((w) => whenHolds(w, f)), [true, true, true, false, true, false], "when: the four words; an unknown one is false");
  const acts = [{ id: "g", on: "pane:terminal", when: "always" }, { id: "x", on: "pane:terminal", when: "session.agent" }, { id: "o", on: "files:editor" }];
  eq([actionsOn(acts, "pane:terminal", f).map((x) => x.id), actionsOn(acts, "files:editor", f).map((x) => x.id)], [["g"], ["o"]], "actions by where they go and when they hold");
  // Moving a pane to another tab.
  const mv = movePaneIn(l, "np", l.tabs[0].id);
  if (typeof mv === "string") throw new Error(mv);
  eq([mv.tabs.length, mv.tabs[0].panes.map(paneKind), mv.focus], [1, ["terminal", "files:editor", "notes:pad"], "np"], "moved: its emptied tab goes");
  eq(typeof movePaneIn(mv, term, "nope"), "string", "no such tab");
  const four = openPaneIn(l, "notes:pad", { where: "tab" }, "n2").lay;
  eq(typeof movePaneIn(movePaneIn(four, "np", l.tabs[0].id) as Lay, "n2", l.tabs[0].id), "string", "three at most");
}

/** The sessions' list changed: one gone and one new in one answer is a rename (its panes follow); gone, its panes go. */
export function followIn(l: Lay, before: string[], after: string[]): Lay {
  const gone = before.filter((n) => !after.includes(n));
  const added = after.filter((n) => !before.includes(n));
  if (!gone.length) return l;
  if (gone.length === 1 && added.length === 1) {
    const [was, now] = [gone[0], added[0]];
    const tabs = l.tabs.map((t) => ({ ...t, panes: t.panes.map((p) => (p.session === was ? { ...p, session: now } : p)) }));
    return { ...l, tabs };
  }
  return settle(lift(l, gone), l);
}
/** `[[tabs]]` read: a pane whose session is gone dropped (`known` null: all kept), at most three, one shown. */
export function fromSaved(list: SavedTab[], known: string[] | null, fresh: () => string, fronts?: string[]): Lay {
  const tabs: DeskTab[] = [];
  let shown: string | null = null;
  const seen = new Set<string>();
  for (const s of list) {
    const id = fresh();
    const at = tabs.length;
    // An old file tab (before decision 0184): a Files pane holding the file, as the Files extension opens one now.
    if (s.file) {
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
/** What `[[tabs]]` gets: a view's tab is not saved (the file has no field for one); an extension pane is its kind and state (a web page: `browser:page <address>`). */
export function toSaved(l: Lay, fronts?: ReadonlySet<string>): SavedTab[] {
  return l.tabs.filter((t) => !t.view).map((t) => {
    const s: SavedTab = { ...(t.name ? { name: t.name } : {}), ...(t.panes.length > 1 ? { split: t.split } : {}), panes: t.panes.map((p) => (p.kind !== undefined ? (p.state ? `${p.kind} ${p.state}` : p.kind) : p.session)), ...itemsSaved(t) };
    if (t.folder) s.folder = t.folder;
    if (t.id === l.shown || fronts?.has(t.id)) s.shown = true;
    return s;
  });
}

/** The tab moves' cases; `tabs.test.ts` runs it. */
export function selfCheckTabs(): void {
  const eq = (a: unknown, b: unknown, what: string) => {
    if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
  };
  let n = 0;
  const fresh = () => `i${++n}`;
  const sessionsOf = (l: Lay) => l.tabs.map((t) => (t.view ? `view:${t.view.key}` : t.panes.map((p) => p.session).join(t.split === "row" ? "|" : "/")));
  const shownOf = (l: Lay) => sessionsOf(l)[l.tabs.findIndex((t) => t.id === l.shown)];
  const focusOf = (l: Lay) => l.tabs.flatMap((t) => t.panes).find((p) => p.id === l.focus)?.session ?? null;
  const ok = (r: Lay | string): Lay => {
    if (typeof r === "string") throw new Error(r);
    return r;
  };
  const empty: Lay = { tabs: [], shown: null, focus: null };
  let l = openIn(empty, "a", fresh);
  l = openIn(l, "b", fresh);
  eq(sessionsOf(l), ["a", "b"], "a press opens its own tab, nothing replaced");
  eq(shownOf(l), "b", "the new one shows");
  l = openIn(l, "a", fresh);
  eq([sessionsOf(l).length, shownOf(l)], [2, "a"], "an open session's tab shows");
  l = ok(besideIn(l, "c", fresh));
  eq(sessionsOf(l), ["a|c", "b"], "beside the focused pane");
  l = ok(besideIn(l, "b", fresh));
  eq(sessionsOf(l), ["a|c|b"], "a session shown elsewhere moves; its emptied tab goes");
  eq(typeof besideIn(l, "d", fresh), "string", "three at most");
  l = closePaneIn(l, l.tabs[0].panes[1].id);
  eq([sessionsOf(l), focusOf(l)], [["a|b"], "b"], "a pane closes; the neighbour has the keys");
  eq(typeof splitIn(l, l.tabs[0].panes[0].id, "column", "d", fresh), "string", "one way per group");
  l = toNewTabIn(l, l.tabs[0].panes[1].id, fresh);
  eq([sessionsOf(l), shownOf(l)], [["a", "b"], "b"], "a pane to a new tab, right of its group");
  l = ok(splitIn(l, l.tabs[0].panes[0].id, "column", "d", fresh));
  eq(sessionsOf(l), ["a/d", "b"], "split down");
  l = ok(dropIn(l, { tab: l.tabs[1].id }, l.tabs[0].panes[0].id, "top", fresh));
  eq(sessionsOf(l), ["b/a/d"], "a tab dropped on a pane's top joins above it");
  l = swapIn(l, l.tabs[0].panes[0].id, "d");
  eq(sessionsOf(l), ["d/a/b"], "swap with the pane that showed it");
  l = swapIn(l, l.tabs[0].panes[0].id, "e");
  eq(sessionsOf(l), ["e/a/b"], "a session in no pane takes the pane's place");
  l = renameIn(l, l.tabs[0].id, "work");
  eq(tabName(l.tabs[0]), "work", "renamed");
  eq(tabName(renameIn(l, l.tabs[0].id, " ").tabs[0]), "e +2", "first +N");
  l = openIn(l, "z", fresh);
  l = reorderIn(l, l.tabs[1].id, l.tabs[0].id);
  eq(sessionsOf(l), ["z", "e/a/b"], "reorder");
  eq(sessionsOf(closeRightIn(l, l.tabs[0].id)), ["z"], "close to the right");
  eq(sessionsOf(closeOthersIn(l, l.tabs[1].id)), ["e/a/b"], "close others");
  const c = closeTabIn(l, l.tabs[0].id);
  eq([sessionsOf(c), shownOf(c)], [["e/a/b"], "e/a/b"], "close the shown tab: its neighbour shows");
  eq(sessionsOf(followIn(l, ["a", "b", "e", "z"], ["a", "b2", "e", "z"])), ["z", "e/a/b2"], "a rename follows");
  eq(sessionsOf(followIn(l, ["a", "b", "e", "z"], ["b", "e"])), ["e/b"], "deleted sessions' panes go");
  const saved = toSaved(l);
  eq(saved[1], { name: "work", split: "column", panes: ["e", "a", "b"] }, "saved group");
  eq(saved[0], { panes: ["z"], shown: true }, "saved shown");
  // An old `file = …` tab (before decision 0184) reads as a Files pane holding that file; it is saved as one.
  const back = fromSaved([...saved, { file: "C:/x/retry.ts", from: "e" }], ["e", "b", "z"], fresh);
  const fp = back.tabs[2].panes[0];
  eq([sessionsOf(back).slice(0, 2), shownOf(back), focusOf(back)], [["z", "e/b"], "z", "z"], "restored; a gone session dropped");
  eq([back.tabs[2].panes.length, fp.kind, fp.items, fp.item], [1, "files:editor", [{ id: "C:/x/retry.ts", title: "retry.ts" }], "C:/x/retry.ts"], "an old file tab: a Files pane with its item");
  eq(toSaved(back)[2], { panes: ["files:editor"], items: { "files:editor": ["C:/x/retry.ts"] }, item: { "files:editor": "C:/x/retry.ts" } }, "never written back as a file tab");
  let v = viewIn(l, "git-graph:graph", "Git graph", fresh);
  v = openIn(v, "z", fresh);
  v = viewIn(v, "git-graph:graph", "Git graph", fresh);
  eq([sessionsOf(v).filter((x) => x.startsWith("view:")).length, shownOf(v), v.focus, tabName(v.tabs.at(-1)!)], [1, "view:git-graph:graph", null, "Git graph"], "a view tab, once, shown with no pane focused");
  eq(typeof dropIn(v, { tab: v.tabs.at(-1)!.id }, v.tabs[0].panes[0].id, "left", fresh), "string", "a view is never in a group");
  eq(sessionsOf(ok(besideIn(v, "q", fresh))).at(-1), "q", "beside a view tab: its own tab");
  eq(toSaved(v).length, l.tabs.length, "a view tab is not saved");
  eq(sessionsOf(closeTabIn(v, v.tabs.at(-1)!.id)), sessionsOf(l), "closed");
  eq(sessionsOf(fromSaved([{ panes: ["gone"] }, { panes: ["a"], shown: true }], ["a"], fresh)), ["a"], "a tab of a gone session is dropped");
  // Web pages (decision 0184 §9): the Browser extension's pane, its address its state; a bare address saved before is one.
  const shape = (x: Lay) => x.tabs.map((t) => t.panes.map((p) => (p.kind === WEB_PAGE ? `web(${p.state ?? ""})` : p.session)).join("|"));
  let w = openPaneIn(openIn(empty, "a", fresh), WEB_PAGE, {}, "w1").lay;
  eq([shape(w), w.focus], [["a|web()"], "w1"], "a web page right of the terminal, focused");
  eq(toSaved(w)[0].panes, ["a", "browser:page"], "no address yet: saved as its kind");
  w = setPaneIn(w, "w1", { state: "http://localhost:3000/", title: "Retry queue" });
  eq(toSaved(w)[0], { split: "row", panes: ["a", "browser:page http://localhost:3000/"], shown: true }, "saved as its kind and address; the title is not saved");
  eq(shape(fromSaved(toSaved(w), ["a"], fresh)), ["a|web(http://localhost:3000/)"], "read back as a web page");
  const moved = toNewTabIn(w, "w1", fresh);
  eq([shape(moved), tabName(moved.tabs[1])], [["a", "web(http://localhost:3000/)"], "Retry queue"], "moved to its own tab, named by its page");
  let fullTab = ok(besideIn(openIn(empty, "a", fresh), "b", fresh));
  fullTab = ok(besideIn(fullTab, "c", fresh));
  eq(shape(openPaneIn(fullTab, WEB_PAGE, {}, "w2").lay), ["a|b|c", "web()"], "a full tab: the web page gets its own");
  eq(shape(followIn(w, ["a"], [])), ["web(http://localhost:3000/)"], "its session deleted: the web page stays");
  // A bare address saved before decision 0184 (and a file of this computer, decision 0181) is a web page at it.
  eq(["http://a", "https://a/b", "/Users/me/a.html", "~/site", "C:\\site\\i.html", "c:/site", "file:///C:/a"].map(isAddress), [true, true, true, true, true, true, true], "bare addresses");
  eq(["localhost:3000", "browser:page", "files:editor x", "~me", "site/index.html", "C:site", "a"].map(isAddress), [false, false, false, false, false, false, false], "not bare addresses");
  const restored = fromSaved([{ panes: ["a", "file:///C:/site/index.html", "http://localhost:5173/"] }], ["a"], fresh);
  eq([shape(restored), toSaved(restored)[0].panes], [["a|web(file:///C:/site/index.html)|web(http://localhost:5173/)"], ["a", "browser:page file:///C:/site/index.html", "browser:page http://localhost:5173/"]], "an old bare address is a web page again, and saved as one");
  // Extension panes (decision 0184 §2, §3, §5, §8).
  const kinds = (x: Lay) => x.tabs.map((t) => t.panes.map(paneKind).join("|"));
  const pn = (x: Lay, pane: string) => x.tabs.flatMap((t) => t.panes).find((p) => p.id === pane)!;
  const fold = (x: Lay, i: number, folder: string): Lay => ({ ...x, tabs: x.tabs.map((t, n) => (n === i ? { ...t, folder } : t)) });
  const plain = openIn(empty, "a", fresh);
  const ed = openPaneIn(plain, "files:editor", { once: "tab", items: true }, "ed");
  eq([kinds(ed.lay), ed.lay.focus === ed.pane, pn(ed.lay, "ed").session], [["terminal|files:editor"], true, "pane:ed"], "an extension pane beside the focused one; its session is pane:<id>");
  const term = ed.lay.tabs[0].panes[0].id;
  const again = openPaneIn({ ...ed.lay, focus: term }, "files:editor", { once: "tab" }, "ed2");
  eq([again.pane, again.lay.focus, kinds(again.lay)], ["ed", "ed", ["terminal|files:editor"]], "once tab: the shown tab's pane is focused, nothing opened");
  // once folder: the folder's tab shows, its pane focused; another folder gets its own.
  let f = openPaneIn(fold(plain, 0, "/r"), "files:editor", {}, "f1").lay;
  f = fold(openIn(f, "b", fresh), 1, "/r");
  const hit = openPaneIn(f, "files:editor", { once: "folder" }, "f2");
  eq([hit.pane, hit.lay.shown === f.tabs[0].id, kinds(hit.lay)], ["f1", true, ["terminal|files:editor", "terminal"]], "once folder: the folder's tab shows, its pane focused, nothing new");
  eq(kinds(openPaneIn(fold(f, 1, "/s"), "files:editor", { once: "folder" }, "f3").lay), ["terminal|files:editor", "terminal|files:editor"], "once folder: another folder, its own pane");
  // beside: the n + 1 rule; a full tab, a column, no anchor, `of`, a tab of its own.
  const full = openPaneIn(openPaneIn(plain, "notes:pad", {}, "n1").lay, "notes:pad", {}, "n2").lay;
  const own = openPaneIn(full, "notes:pad", {}, "n3");
  eq([kinds(own.lay), own.lay.shown === own.lay.tabs[1].id, own.lay.focus], [["terminal|notes:pad|notes:pad", "notes:pad"], true, "n3"], "beside in a full tab: its own tab");
  const c0 = openIn(empty, "a", fresh);
  const col = ok(splitIn(c0, c0.tabs[0].panes[0].id, "column", "b", fresh));
  eq([kinds(openPaneIn(col, "notes:pad", {}, "c1").lay), openPaneIn(col, "notes:pad", {}, "c1").lay.tabs[0].split], [["terminal|terminal", "notes:pad"], "column"], "beside in a column: its own tab, the column kept");
  eq(kinds(openPaneIn(empty, "notes:pad", {}, "e0").lay), ["notes:pad"], "no tab: a tab of its own");
  const ofP = openPaneIn(ed.lay, "notes:pad", { of: term }, "o1");
  eq(kinds(ofP.lay), ["terminal|notes:pad|files:editor"], "beside the pane named by `of`");
  const tabbed = openPaneIn(plain, "notes:pad", { where: "tab", title: "Pad", icon: "pad" }, "t1");
  eq([kinds(tabbed.lay), tabbed.lay.shown === tabbed.lay.tabs[1].id, pn(tabbed.lay, "t1").title, pn(tabbed.lay, "t1").icon], [["terminal", "notes:pad"], true, "Pad", "pad"], "where tab: its own tab, with a title and icon");
  // Items: opened twice is one item; the shown one hands over right, else left; the last closed closes the pane.
  const ids = (x: Lay, pane: string) => { const p = pn(x, pane); return [p.items?.map((i) => i.id), p.item]; };
  const it = openItemIn(openItemIn(plain, "files:editor", { id: "src/a.ts", title: "a.ts" }, { once: "tab" }, "ii").lay, "files:editor", { id: "src/b.ts", title: "b.ts" }, { once: "tab" }, "zz");
  eq([kinds(it.lay), ids(it.lay, "ii")], [["terminal|files:editor"], [["src/a.ts", "src/b.ts"], "src/b.ts"]], "an item opened in a pane; the next one is shown");
  const twice = openItemIn(it.lay, "files:editor", { id: "src/a.ts", title: "A.ts", icon: "file-type", dirty: true, props: { x: 1 } }, { once: "tab" }, "zz");
  eq([twice.pane, pn(twice.lay, "ii").items, pn(twice.lay, "ii").item], ["ii", [{ id: "src/a.ts", title: "A.ts", icon: "file-type", props: { x: 1 } }, { id: "src/b.ts", title: "b.ts" }], "src/a.ts"], "an item open twice: shown and updated, not added again");
  const trio = ["x1", "x2", "x3"].reduce((x, id) => openItemIn(x, "files:editor", { id, title: id }, { once: "tab" }, "tr").lay, openIn(empty, "a", fresh));
  const close = (shown: string, gone: string) => ids(closeItemIn(showItemIn(trio, "tr", shown), "tr", gone), "tr");
  eq([close("x1", "x1"), close("x3", "x3"), close("x2", "x2"), close("x3", "x1")], [[["x2", "x3"], "x2"], [["x1", "x2"], "x2"], [["x1", "x3"], "x3"], [["x2", "x3"], "x3"]], "closing the shown item: its right neighbour shows, else its left; another item closed: the shown stays");
  const solo = openItemIn(openIn(empty, "a", fresh), "files:editor", { id: "q", title: "q" }, { where: "tab" }, "solo");
  eq([kinds(solo.lay).length, kinds(closeItemIn(solo.lay, "solo", "q"))], [2, ["terminal"]], "the last item closed: its pane closes, and its tab with it");
  // Panes: what a view sets, and what it finds.
  const set = setPaneIn(trio, "tr", { title: "Notes", icon: "pad", badge: "2", state: "rev 3" });
  eq([pn(set, "tr").title, pn(set, "tr").icon, pn(set, "tr").badge, pn(set, "tr").state], ["Notes", "pad", "2", "rev 3"], "a pane's title, icon, badge and state");
  const wp: Pane = { id: "w", session: "pane:w", kind: WEB_PAGE, state: "http://x" };
  eq([paneKind(wp),paneKind(trio.tabs[0].panes[0]), paneKind(pn(trio, "tr")), paneName(pn(trio, "tr")), paneName(pn(set, "tr"))], ["browser:page", "terminal", "files:editor", "files:editor", "Notes"], "a pane's kind and name");
  eq([findPanesIn(trio, { kind: "files:editor" }).map((p) => p.id), findPanesIn(trio, {}).length, findPanesIn(trio, { kind: "files:editor", tab: "nope" }).length, findPanesIn(trio, { kind: "terminal" }).length], [["tr"], 2, 0, 1], "panes by kind and by tab");
  // Saved: kind and state (with a space), items by kind, the shown one; read back the same.
  const sv = openItemIn(openIn(empty, "a", fresh), "files:editor", { id: "src/a.ts", title: "a.ts" }, { once: "tab", state: "rev 2" }, "sv");
  const sv2 = openItemIn(sv.lay, "files:editor", { id: "src/b.ts", title: "b.ts" }, { once: "tab" }, "sv");
  const savedX = toSaved(sv2.lay);
  eq(savedX[0], { split: "row", panes: ["a", "files:editor rev 2"], items: { "files:editor": ["src/a.ts", "src/b.ts"] }, item: { "files:editor": "src/b.ts" }, shown: true }, "an extension pane saved as its kind and state, its items and shown item by kind");
  const back2 = fromSaved(savedX, ["a"], fresh);
  const rp = back2.tabs[0].panes[1];
  eq([kinds(back2), paneKind(rp), rp.state, rp.items, rp.item, rp.session.startsWith("pane:")], [["terminal|files:editor"], "files:editor", "rev 2", [{ id: "src/a.ts", title: "a.ts" }, { id: "src/b.ts", title: "b.ts" }], "src/b.ts", true], "read back: kind, state with a space, items titled by file name, the shown one");
  eq(toSaved(back2)[0], savedX[0], "saved again the same");
  const fb = fromSaved([{ panes: ["files:editor"], items: { "files:editor": ["x/y.md", "z"] }, item: { "files:editor": "nope" } }], [], fresh);
  eq([fb.tabs[0].panes[0].item, fb.tabs[0].panes[0].items?.map((i) => i.title)], ["x/y.md", ["y.md", "z"]], "a saved shown item that is gone: the first one");
  eq(sessionsOf(fromSaved([{ panes: ["Gone", "a"], shown: true }], ["a"], fresh)), ["a"], "a token that is no kind and no session is dropped");
  eq(sessionsOf(fromSaved([{ panes: ["files:tree"] }], ["files:tree"], fresh)), ["files:tree"], "a known session named like a kind is a session");
}
