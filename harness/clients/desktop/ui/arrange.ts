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
/** The Files extension's file surface: what a file tab shows (opened by a file, never by itself). */
export const FILE_VIEW = "files:file";
/** The views a session can open as a tab (the pane menu's Open view): placed `tab`, not hidden, applying to it. */
export function tabViewsFor<V extends { key: string; place: string; shows?: string }>(views: V[], hidden: string[], s: SessionFacts): V[] {
  return views.filter((v) => v.place === "tab" && v.key !== FILE_VIEW && !hidden.includes(v.key) && applies(v.shows, s));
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
  const tv = [...pv, { key: "git-graph:graph", place: "tab", shows: "repository" }, { key: "search:tab", place: "tab" }, { key: FILE_VIEW, place: "tab" }];
  eq(tabViewsFor(tv, [], { repo: true, agent: false }).map((v) => v.key), ["git-graph:graph", "search:tab"], "a repository: its tab views, never the file view");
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

export interface Pane {
  id: string;
  /** The session it shows; a web pane has a key of its own here (`web:<id>`), so every move treats it as any pane. */
  session: string;
  /** A web pane (decision 0178): the address it is at, empty before the first one. */
  web?: string;
  /** A web pane's page title, once the page gave one: its tab's name. Never saved. */
  title?: string;
}
export interface DeskTab {
  id: string;
  name?: string;
  split: "row" | "column";
  panes: Pane[];
  file?: { path: string; from?: string };
  /** A view's tab (a view placed `tab`): its key and title; like a file tab, never in a group and never saved. */
  view?: { key: string; title: string };
  /** The folder it shows under (decision 0179) when nothing in it says one: a view's tab, a web page alone, a file opened from no session. */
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
  file?: string;
  from?: string;
  folder?: string;
}
export type Edge = "left" | "right" | "top" | "bottom";
/** A tab holds this many panes at most. */
export const MAX_PANES = 3;

/** A tab that shows a view, not panes: a file's or a view's. */
export const paneless = (t: DeskTab) => !!(t.file || t.view);
/** The view a paneless tab shows. */
export const viewKeyOf = (t: DeskTab | undefined): string | undefined => (t?.file ? FILE_VIEW : t?.view?.key);
/** The tab holding `pane`. */
export const tabWith = (l: Lay, pane: string | null) => l.tabs.find((t) => t.panes.some((p) => p.id === pane));
/** Where `session` shows: its tab and its pane. */
export function whereIn(l: Lay, session: string): { tab: string; pane: string } | null {
  for (const t of l.tabs) for (const p of t.panes) if (p.session === session) return { tab: t.id, pane: p.id };
  return null;
}
/** Whether a saved pane or a typed text is a web address. */
export const isUrl = (s: string) => /^https?:\/\//i.test(s);
/** A file or folder of this computer (decision 0181): an absolute path (`/…`, `C:\…`, `C:/…`), `~/…`, or `file://…`. */
export const isLocal = (s: string) => /^(file:\/\/|~([\\/]|$)|\/|[a-z]:[\\/])/i.test(s.trim());
/** A scheme other than http, https or file (javascript:, a custom one): no web pane opens it. */
export const hasOtherScheme = (s: string) => {
  const t = s.trim();
  return !isUrl(t) && !isLocal(t) && /^[a-z][a-z0-9+.-]*:\/\//i.test(t);
};
/** What a person typed as an address: a scheme added when it has none (http for this computer, https for the rest). A local path or another scheme is kept as typed. */
export function toUrl(typed: string): string {
  const t = typed.trim();
  if (!t || isUrl(t) || isLocal(t) || hasOtherScheme(t)) return t;
  return (/^(localhost|127\.|\[::1\]|0\.0\.0\.0|\d+\.\d+\.\d+\.\d+)/i.test(t) ? "http://" : "https://") + t;
}
/** The loopback base of a served root (`http://127.0.0.1:<port>/<token>/`), from a `orrery.serveLocal` url. */
export const loopbackBase = (url: string) => /^http:\/\/127\.0\.0\.1:\d+\/[^/?#]+\//.exec(url)?.[0] ?? "";
/** A web view's address under a served root, as the disk's `file:///…` (bases: loopback base → the root's `file:///…/`); any other address as it is. */
export function fromLoopback(url: string, bases: Record<string, string>): string {
  const base = loopbackBase(url);
  return base && bases[base] ? bases[base] + url.slice(base.length) : url;
}
/** A web pane's name: a file's or folder's name, else its address without the scheme and a last slash; "Browser" before the first one. */
export const webName = (url: string) => {
  if (isLocal(url)) {
    const name = url.replace(/[\\/]+$/, "").split(/[\\/]/).pop() ?? "";
    try {
      return decodeURIComponent(name) || url;
    } catch {
      return name || url;
    }
  }
  return url.replace(/^https?:\/\//i, "").replace(/\/$/, "") || "Browser";
};
/** A pane's name: its session's, or a web pane's address. */
export const paneName = (p: Pane) => (p.web !== undefined ? p.title || webName(p.web) : p.session);
/** A tab's name: its own, else "first +N" for a group, else its session's or file's. */
export function tabName(t: DeskTab): string {
  if (t.name) return t.name;
  if (t.view) return t.view.title;
  if (t.file) return t.file.path.slice(Math.max(t.file.path.lastIndexOf("/"), t.file.path.lastIndexOf("\\")) + 1);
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
/** A web pane right of `pane` in its tab (decision 0178); a tab of its own when that tab is full, is one column, or `pane` is in none. */
export function webIn(l: Lay, pane: string | null, url: string, fresh: () => string): Lay {
  const id = fresh();
  const web: Pane = { id, session: `web:${id}`, web: url };
  const t = tabWith(l, pane);
  if (!t || t.panes.length >= MAX_PANES || (t.panes.length > 1 && t.split !== "row")) {
    const tab: DeskTab = { id: fresh(), split: "row", panes: [web] };
    return { tabs: [...l.tabs, tab], shown: tab.id, focus: id };
  }
  const i = t.panes.findIndex((p) => p.id === pane) + 1;
  const panes = [...t.panes.slice(0, i), web, ...t.panes.slice(i)];
  return { tabs: l.tabs.map((x) => (x.id === t.id ? { ...x, split: "row", panes } : x)), shown: t.id, focus: id };
}
/** A web pane went to `url`. */
export const navigatedIn = (l: Lay, pane: string, url: string, title = ""): Lay => ({ ...l, tabs: l.tabs.map((t) => (t.panes.some((p) => p.id === pane) ? { ...t, panes: t.panes.map((p) => (p.id === pane ? { ...p, web: url, title } : p)) } : t)) });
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
  if (paneless(src)) return `A ${src.file ? "file" : "view"} tab is never in a group: drop a session's tab instead.`;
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
/** A file in its own tab, or the tab that has it shown. */
export function fileIn(l: Lay, path: string, from: string | undefined, fresh: () => string): Lay {
  const same = (a: string) => a.replace(/\\/g, "/").toLowerCase() === path.replace(/\\/g, "/").toLowerCase();
  const had = l.tabs.find((t) => t.file && same(t.file.path));
  if (had) return { ...l, shown: had.id, focus: null };
  const tab: DeskTab = { id: fresh(), split: "row", panes: [], file: from ? { path, from } : { path } };
  return { tabs: [...l.tabs, tab], shown: tab.id, focus: null };
}
/** A view in its own tab, or the tab that has it shown (one per view). */
export function viewIn(l: Lay, key: string, title: string, fresh: () => string): Lay {
  const had = l.tabs.find((t) => t.view?.key === key);
  if (had) return { ...l, shown: had.id, focus: null };
  const tab: DeskTab = { id: fresh(), split: "row", panes: [], view: { key, title } };
  return { tabs: [...l.tabs, tab], shown: tab.id, focus: null };
}
/** The sessions' list changed: one gone and one new in one answer is a rename (its panes follow); gone, its panes go. */
export function followIn(l: Lay, before: string[], after: string[]): Lay {
  const gone = before.filter((n) => !after.includes(n));
  const added = after.filter((n) => !before.includes(n));
  if (!gone.length) return l;
  if (gone.length === 1 && added.length === 1) {
    const [was, now] = [gone[0], added[0]];
    const tabs = l.tabs.map((t) => ({
      ...t,
      panes: t.panes.map((p) => (p.session === was ? { ...p, session: now } : p)),
      ...(t.file?.from === was ? { file: { ...t.file, from: now } } : {}),
    }));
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
    if (s.file) tabs.push({ id, split: "row", panes: [], file: s.from ? { path: s.file, from: s.from } : { path: s.file } });
    else {
      // An address is a web pane (two may show the same one); the rest are sessions.
      // A `file:///…` is a web pane on the disk (decision 0181): served again when it shows.
      const web = (n: string) => isUrl(n) || isLocal(n);
      const names = (s.panes ?? []).filter((n) => web(n) || ((!known || known.includes(n)) && !seen.has(n))).slice(0, MAX_PANES);
      if (!names.length) continue;
      names.forEach((n) => web(n) || seen.add(n));
      const paneOf = (n: string): Pane => {
        const pid = fresh();
        return web(n) ? { id: pid, session: `web:${pid}`, web: n } : { id: pid, session: n };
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
/** What `[[tabs]]` gets: a view's tab is not saved (the file has no field for one); a web pane is its address, one with none yet is left out. */
export function toSaved(l: Lay, fronts?: ReadonlySet<string>): SavedTab[] {
  const kept = l.tabs.map((t) => ({ ...t, panes: t.panes.filter((p) => p.web !== "") })).filter((t) => paneless(t) || t.panes.length > 0);
  return kept.filter((t) => !t.view).map((t) => {
    const s: SavedTab = t.file ? { file: t.file.path, ...(t.file.from ? { from: t.file.from } : {}) } : { ...(t.name ? { name: t.name } : {}), ...(t.panes.length > 1 ? { split: t.split } : {}), panes: t.panes.map((p) => p.web ?? p.session) };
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
  const sessionsOf = (l: Lay) => l.tabs.map((t) => (t.view ? `view:${t.view.key}` : t.file ? `file:${t.file.path}` : t.panes.map((p) => p.session).join(t.split === "row" ? "|" : "/")));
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
  l = fileIn(l, "C:/x/retry.ts", "e", fresh);
  l = fileIn(l, "c:\\x\\retry.ts", "e", fresh);
  eq([sessionsOf(l), l.focus], [["e/a/b", "file:C:/x/retry.ts"], null], "a file tab, once");
  eq(typeof dropIn(l, { tab: l.tabs[1].id }, l.tabs[0].panes[0].id, "left", fresh), "string", "a file is never in a group");
  l = openIn(l, "z", fresh);
  l = reorderIn(l, l.tabs[2].id, l.tabs[0].id);
  eq(sessionsOf(l), ["z", "e/a/b", "file:C:/x/retry.ts"], "reorder");
  eq(sessionsOf(closeRightIn(l, l.tabs[1].id)), ["z", "e/a/b"], "close to the right");
  eq(sessionsOf(closeOthersIn(l, l.tabs[1].id)), ["e/a/b"], "close others");
  const c = closeTabIn(l, l.tabs[0].id);
  eq([sessionsOf(c), shownOf(c)], [["e/a/b", "file:C:/x/retry.ts"], "e/a/b"], "close the shown tab: its neighbour shows");
  eq(sessionsOf(followIn(l, ["a", "b", "e", "z"], ["a", "b2", "e", "z"])), ["z", "e/a/b2", "file:C:/x/retry.ts"], "a rename follows");
  eq(sessionsOf(followIn(l, ["a", "b", "e", "z"], ["b", "e"])), ["e/b", "file:C:/x/retry.ts"], "deleted sessions' panes go");
  const saved = toSaved(l);
  eq(saved[1], { name: "work", split: "column", panes: ["e", "a", "b"] }, "saved group");
  eq(saved[0], { panes: ["z"], shown: true }, "saved shown");
  eq(saved[2], { file: "C:/x/retry.ts", from: "e" }, "saved file");
  const back = fromSaved(saved, ["e", "b", "z"], fresh);
  eq([sessionsOf(back), shownOf(back), focusOf(back)], [["z", "e/b", "file:C:/x/retry.ts"], "z", "z"], "restored; a gone session dropped");
  let v = viewIn(l, "git-graph:graph", "Git graph", fresh);
  v = openIn(v, "z", fresh);
  v = viewIn(v, "git-graph:graph", "Git graph", fresh);
  eq([sessionsOf(v).filter((x) => x.startsWith("view:")).length, shownOf(v), v.focus, tabName(v.tabs.at(-1)!)], [1, "view:git-graph:graph", null, "Git graph"], "a view tab, once, shown with no pane focused");
  eq(typeof dropIn(v, { tab: v.tabs.at(-1)!.id }, v.tabs[0].panes[0].id, "left", fresh), "string", "a view is never in a group");
  eq(sessionsOf(ok(besideIn(v, "q", fresh))).at(-1), "q", "beside a view tab: its own tab");
  eq(toSaved(v).length, l.tabs.length, "a view tab is not saved");
  eq(sessionsOf(closeTabIn(v, v.tabs.at(-1)!.id)), sessionsOf(l), "closed");
  eq(sessionsOf(fromSaved([{ panes: ["gone"] }, { panes: ["a"], shown: true }], ["a"], fresh)), ["a"], "a tab of a gone session is dropped");
  // Web panes (decision 0178).
  const shape = (x: Lay) => x.tabs.map((t) => t.panes.map((p) => (p.web !== undefined ? `web(${p.web})` : p.session)).join("|"));
  let w = openIn(empty, "a", fresh);
  w = webIn(w, w.focus, "", fresh);
  eq([shape(w), tabName(w.tabs[0])], [["a|web()"], "a +1"], "a web pane right of the terminal, focused");
  eq(toSaved(w)[0].panes, ["a"], "no address yet: not saved");
  w = navigatedIn(w, w.focus!, "http://localhost:3000/");
  eq(toSaved(w)[0], { split: "row", panes: ["a", "http://localhost:3000/"], shown: true }, "saved as its address");
  eq(shape(fromSaved(toSaved(w), ["a"], fresh)), ["a|web(http://localhost:3000/)"], "read back as a web pane");
  const moved = toNewTabIn(w, w.focus!, fresh);
  eq([shape(moved), tabName(moved.tabs[1])], [["a", "web(http://localhost:3000/)"], "localhost:3000"], "moved to its own tab, named by its address");
  const titled = navigatedIn(moved, moved.focus!, "http://localhost:3000/", "Retry queue");
  eq([tabName(titled.tabs[1]), toSaved(titled)[1].panes], ["Retry queue", ["http://localhost:3000/"]], "named by its page's title once it has one; the title is not saved");
  let fullTab = ok(besideIn(openIn(empty, "a", fresh), "b", fresh));
  fullTab = ok(besideIn(fullTab, "c", fresh));
  eq(shape(webIn(fullTab, fullTab.focus, "", fresh)), ["a|b|c", "web()"], "a full tab: the web pane gets its own");
  eq(shape(followIn(w, ["a"], [])), ["web(http://localhost:3000/)"], "its session deleted: the web pane stays");
  eq([toUrl("localhost:5173"), toUrl("example.com/x"), toUrl(" https://a.b "), toUrl("")], ["http://localhost:5173", "https://example.com/x", "https://a.b", ""], "a typed address gets its scheme");
  eq([toUrl("file:///Users/x/a.html"), toUrl(" javascript://x "), hasOtherScheme("file:///a"), hasOtherScheme("javascript://x"), hasOtherScheme("localhost:5173"), hasOtherScheme("http://a")], ["file:///Users/x/a.html", "javascript://x", false, true, false, false], "a non-web scheme is kept as typed, not given https://; file: is not another scheme");
  // Decision 0181: a file or folder of this computer.
  eq(["/Users/me/a.html", "~/site", "~", "C:\\site\\i.html", "c:/site", "file:///C:/a", " file:///x "].map(isLocal), [true, true, true, true, true, true, true], "local addresses");
  eq(["localhost:3000", "example.com/a", "http://a", "~me", "site/index.html", "C:site", "javascript://x"].map(isLocal), [false, false, false, false, false, false, false], "not local addresses");
  eq([toUrl("C:\\site\\index.html"), toUrl(" ~/site "), toUrl("/tmp/a.html")], ["C:\\site\\index.html", "~/site", "/tmp/a.html"], "a local address is kept as typed");
  const bases = { "http://127.0.0.1:5000/ab12/": "file:///C:/site/" };
  eq(loopbackBase("http://127.0.0.1:5000/ab12/index.html"), "http://127.0.0.1:5000/ab12/", "the loopback base of a served url");
  eq([fromLoopback("http://127.0.0.1:5000/ab12/docs/a%20b.html#x", bases), fromLoopback("http://127.0.0.1:5000/ab12/", bases), fromLoopback("http://127.0.0.1:5000/zz/x.html", bases), fromLoopback("https://example.com/", bases)], ["file:///C:/site/docs/a%20b.html#x", "file:///C:/site/", "http://127.0.0.1:5000/zz/x.html", "https://example.com/"], "a loopback address shown as the disk's");
  eq([webName("file:///C:/site/a%20b.html"), webName("file:///C:/site/"), webName("http://localhost:3000/")], ["a b.html", "site", "localhost:3000"], "a local pane is named by its file or folder");
  const restored = fromSaved([{ panes: ["a", "file:///C:/site/index.html"] }], ["a"], fresh);
  eq(shape(restored), ["a|web(file:///C:/site/index.html)"], "a saved file: address is a web pane again");
}
