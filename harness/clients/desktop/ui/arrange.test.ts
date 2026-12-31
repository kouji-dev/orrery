// The layout's pure moves under node, no dependency: `node --test harness/clients/desktop/ui/arrange.test.ts` (node
// 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { besideIn, buttonsFor, closeItemIn, closeOthersIn, closePaneIn, closeTabIn, copiesOf, deskOf, draft, dropAt, dropIn, followFolders, followIn, fromSaved, isChanges, keepPlaces, openIn, openItemIn, openPaneIn, order, place, placeIn, rowsOf, shift, shortDir, spot, tabViewsFor, toSaved, viewIcon, type Lay, type Region, type SessionFacts } from "./arrange.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
};
const pv = [
  { key: "files:tree", place: "pane.left", shows: "agent" },
  { key: "changes:panel", place: "pane.right", shows: "repository" },
  { key: "review:panel", place: "pane.right", shows: "agent" },
  { key: "notes:panel", place: "pane.right" },
  { key: "perf:bar", place: "footer" },
];
const views = [
  { key: "a", title: "A", place: "pane.right" },
  { key: "t", title: "T", place: "tab" },
  { key: "b", title: "B", place: "pane.right" },
  { key: "c", title: "C", place: "below" },
];
const rows = () => rowsOf(views, ["c"], { left: ["gone"], right: ["a"], hidden: ["gone"] });

test("Layout: a session's buttons, right's order then left's, by `shows`", () => {
  const keysOf = (s: SessionFacts, hidden: string[] = []) => buttonsFor(pv, hidden, s).map((v) => v.key);
  eq(keysOf({ repo: false, agent: false }), ["notes:panel"], "a plain shell: only always");
  eq(keysOf({ repo: true, agent: false }), ["changes:panel", "notes:panel"], "a repository");
  eq(keysOf({ repo: true, agent: true }), ["changes:panel", "review:panel", "notes:panel", "files:tree"], "an agent in a repository");
  eq(keysOf({ repo: true, agent: true }, ["review:panel"]), ["changes:panel", "notes:panel", "files:tree"], "hidden stays out");
});

test("Layout: a session's tab views", () => {
  const tv = [...pv, { key: "git-graph:graph", place: "tab", shows: "repository" }, { key: "search:tab", place: "tab" }];
  eq(tabViewsFor(tv, [], { repo: true, agent: false }).map((v) => v.key), ["git-graph:graph", "search:tab"], "a repository: its tab views");
  eq(tabViewsFor(tv, ["search:tab"], { repo: false, agent: false }).map((v) => v.key), [], "a plain folder: no Git graph; hidden out");
});

test("Layout: the Changes view is the `changes` extension's alone", () => {
  eq([isChanges({ ext: "changes" }), isChanges({ ext: "changes-rs" }), isChanges({ ext: "files" })], [true, false, false], "changes");
});

test("Layout: a directory with home as ~", () => {
  eq(shortDir("C:\\Users\\me", "C:/Users/me"), "~", "home");
  eq(shortDir("c:/users/me/code/x", "C:\\Users\\me\\"), "~/code/x", "under home, any case");
  eq(shortDir("C:/Users/meow", "C:/Users/me"), "C:/Users/meow", "a sibling is not under home");
  eq(shortDir("/srv/x", ""), "/srv/x", "no home known");
});

test("Layout: rows, moves, hidden, not installed, order", () => {
  const r = rows();
  eq(r.map((x) => `${x.key}:${spot(x)}:${x.installed}`), ["a:right:true", "b:right:true", "c:hidden:true", "gone:hidden:false"], "rows");
  // Moved: last in its new pane; the file keeps the one not installed.
  const moved = place(r, "a", "left");
  eq(draft(moved, ["c", "foot"]), { right: ["b"], left: ["gone", "a"], below: ["c"], hidden: ["foot", "c", "gone"] }, "move");
  eq(place(r, "gone", "right"), r, "not installed stays");
  // Shown again where it was.
  eq(draft(place(r, "c", "below")).hidden, ["gone"], "show");
  eq(place(r, "c", "below").map((x) => x.key), ["a", "b", "c", "gone"], "show in place");
  eq(shift(r, "b", -1).map((x) => x.key), ["b", "a", "c", "gone"], "left");
  eq(shift(r, "a", -1), r, "first stays");
  eq(shift(r, "a", 1, ["a"]), r, "only among the row's tabs");
  eq(order(views, moved).map((v) => `${v.key}@${v.place}`), ["b@pane.right", "c@below", "a@pane.left", "t@tab"], "order");
});

test("Layout: the tab row under a drop", () => {
  const rects = [
    { region: "right" as Region, x: 900, y: 44, w: 300, h: 34 },
    { region: "below" as Region, x: 220, y: 600, w: 680, h: 34 },
  ];
  eq(dropAt(rects, 950, 60), "right", "drop right");
  eq(dropAt(rects, 950, 100), null, "drop nowhere");
});

test("Layout: a view's tab is saved and restored; an uninstalled one is dropped with a line (audit A20)", () => {
  let n = 0;
  const fresh = () => `t${++n}`;
  const lay = { tabs: [{ id: "v", split: "row" as const, panes: [], view: { key: "review:panel", title: "Review" }, folder: "shop" }], shown: "v", focus: null };
  const saved = toSaved(lay);
  eq(saved, [{ view: "review:panel", folder: "shop", shown: true }], "saved as its key");
  const dropped: string[] = [];
  const back = fromSaved([...saved, { view: "gone:panel" }], [], fresh, undefined, [{ key: "review:panel", title: "Review" }], dropped);
  eq(back.tabs.map((t) => [t.view, t.folder]), [[{ key: "review:panel", title: "Review" }, "shop"]], "restored with its title and folder");
  eq(dropped.length === 1 && dropped[0].includes("gone:panel"), true, "the missing view said in a line");
  eq(fromSaved([{ view: "x:y" }, { view: "x:y" }], [], fresh).tabs.map((t) => t.view?.title), ["x:y"], "views not known yet: kept once, titled by key");
});

test("A view's icon: its [surface] icon first, then the board's for Files, Changes and Review, else a panel", () => {
  eq(viewIcon({ ext: "notes", icon: "check-circle" }), "check-circle", "its own");
  eq(viewIcon({ ext: "changes", icon: "check-circle" }), "check-circle", "its own over the board's");
  eq(viewIcon({ ext: "changes" }), "commit", "the board's");
  eq(viewIcon({ ext: "notes" }), "panel", "none: a panel");
});

const lay = (...tabs: string[][]) => ({ tabs: tabs.map((panes, i) => ({ id: `t${i}`, split: "row" as const, panes: panes.map((session) => ({ id: `p-${session}`, session })) })), shown: "t0", focus: null });
const shown = (l: { tabs: { panes: { id: string; session: string }[] }[] }) => l.tabs.map((t) => t.panes.map((p) => `${p.id}=${p.session}`).join(" "));

test("two_renames_in_one_answer_keep_both_panes", () => {
  const l = lay(["a", "b"], ["c"]);
  const before = [{ id: "s-1", name: "a" }, { id: "s-2", name: "b" }, { id: "s-3", name: "c" }];
  eq(shown(followIn(l, before, [{ id: "s-1", name: "a2" }, { id: "s-2", name: "b2" }, { id: "s-3", name: "c" }])), ["p-a=a2 p-b=b2", "p-c=c"], "both renamed: both panes follow");
  eq(shown(followIn(l, before, [{ id: "s-1", name: "b" }, { id: "s-2", name: "a" }, { id: "s-3", name: "c" }])), ["p-a=b p-b=a", "p-c=c"], "two that take each other's name");
  eq(shown(followIn(l, before, [{ id: "s-1", name: "a2" }, { id: "s-2", name: "b" }])), ["p-a=a2 p-b=b"], "a rename and a delete in one answer");
  eq(shown(followIn(l, before, [{ id: "s-1", name: "a" }, { id: "s-2", name: "b" }, { id: "s-9", name: "new" }])), ["p-a=a p-b=b"], "one deleted and one made are two sessions: no pane follows");
  eq(followIn(l, before, before), l, "nothing changed: the same layout");
});

test("a_deleted_sessions_name_taken_by_a_renamed_one_in_one_answer_keeps_one_pane_on_the_right_session", () => {
  const l = lay(["a", "b"]);
  eq(shown(followIn(l, [{ id: "s-1", name: "a" }, { id: "s-2", name: "b" }], [{ id: "s-2", name: "a" }])), ["p-b=a"], "s-1's pane goes; s-2's follows to the name s-1 had");
  eq(shown(followIn(l, [{ id: "s-1", name: "a" }, { id: "s-2", name: "b" }], ["a", "b"])), ["p-a=a p-b=b"], "a list with no ids after one with ids: the names still hold their panes");
});

test("a_row_whose_id_is_made_from_its_name_still_follows_one_rename", () => {
  const l = lay(["a", "b"]);
  eq(shown(followIn(l, [{ id: "n-11111111", name: "a" }, { id: "s-2", name: "b" }], [{ id: "n-22222222", name: "a2" }, { id: "s-2", name: "b" }])), ["p-a=a2 p-b=b"], "a derived id changes with the name: one gone and one new is a rename");
  eq(shown(followIn(l, ["a", "b"], ["a2", "b"])), ["p-a=a2 p-b=b"], "names alone, as before ids");
});

test("desk_sessions_gain_the_id_that_stays_and_keep_the_name_as_id", () => {
  const d = deskOf({ lay: lay(["a"]), folders: [{ name: "f" }], folderOf: {}, front: "f", sessions: [{ id: "s-1", name: "a", folder: "f", running: false, agent: null }, { name: "b", folder: "f", running: false, agent: null }], local: "local" });
  eq(d.sessions.map((s) => [s.id, (s as { sessionId?: string }).sessionId ?? null]), [["a", "s-1"], ["b", null]], "id is the name; sessionId is the row's id");
});

test("Panes: a viewer has one copy for all the files it draws, and none when all are Text", () => {
  const tabs = [{ id: "t", split: "row" as const, panes: [{ id: "ed", session: "pane:ed", kind: "files:editor", items: ["a.csv", "b.csv", "c.csv"].map((id) => ({ id, title: id })), item: "a.csv" }] }];
  const files = { key: "files:editor@ed", ext: "files", pane: "editor", id: "ed" };
  eq(copiesOf(tabs, () => ["tables:table"]), [files, { key: "tables:table@ed", ext: "tables", pane: "table", id: "ed" }], "Files' own, then the viewer's");
  eq(copiesOf(tabs, () => []), [files], "Files' own alone");
});

// ── Places: a folder an extension fills ─────────────────────────────────────────────────────────────────────

const PAGE = "web:page";
const places = new Map([["Web", PAGE]]);
let made = 0;
const fresh = () => `n${++made}`;
/** Session `a` in front, and the place Web with its page `pg` behind it. */
const withPlace = (): Lay => placeIn(openIn({ tabs: [], shown: null, focus: null }, "a", fresh), "Web", PAGE, { state: "one" }, "pg");
const inWeb = (l: Lay): Lay => ({ ...l, shown: "pg/tab", focus: "pg" });
const kept = (was: Lay, next: Lay | string) => {
  if (typeof next === "string") throw new Error(next);
  return keepPlaces(was, next, places, "work", fresh);
};
/** Each tab as `folder: its panes`. */
const folded = (l: Lay) => l.tabs.map((t) => `${t.folder ?? "-"}: ${t.panes.map((p) => (p.kind ? p.id : p.session)).join(" ")}`);

test("a place's tab is never dropped", () => {
  const l = inWeb(withPlace());
  const moves: [string, Lay | string][] = [
    ["close tab", closeTabIn(l, "pg/tab")],
    ["close pane", closePaneIn(l, "pg")],
    ["close others", closeOthersIn(l, l.tabs[0].id)],
    ["dropped on another tab", dropIn(l, { tab: "pg/tab" }, l.tabs[0].panes[0].id, "right", fresh)],
  ];
  for (const [what, next] of moves) {
    const r = kept(l, next);
    eq(folded(r), ["-: a", "Web: pg"], what);
    eq([r.tabs[1].id, r.tabs[1].panes[0].state], ["pg/tab", "one"], `${what}: the same page, its state kept`);
  }
  eq(kept(l, closeTabIn(l, "pg/tab")).shown, "pg/tab", "it was in front: it still is");
  eq(kept(l, l) === l, true, "nothing to mend: the same layout");
  const item = openItemIn(l, PAGE, { id: "x", title: "x" }, { once: "tab" }, "no");
  const empty = closeItemIn(item.lay, "pg", "x", true);
  eq([item.pane, empty.tabs[1].panes[0].items, empty.tabs[1].panes[0].item], ["pg", [], undefined], "its last item closed leaves it empty");
});

test("a second pane goes to a tab of its own in a folder of sessions", () => {
  const l = inWeb(withPlace());
  const beside = kept(l, openPaneIn(l, "notes:pad", {}, "np").lay);
  eq(folded(beside), ["-: a", "Web: pg", "work: np"], "a pane opened beside the page");
  eq([beside.focus, beside.tabs.find((t) => t.id === beside.shown)?.panes[0].id], ["np", "np"], "and it is in front, as the open asked");
  const session = kept(l, besideIn(l, "b", fresh));
  eq(folded(session), ["-: a", "Web: pg", "-: b"], "a session: its own folder, which its row names");
  eq(session.tabs.find((t) => t.id === session.shown)?.panes[0].session, "b", "in front too");
  // As an older app saved it: a terminal beside the page.
  const old: Lay = { tabs: [{ id: "t", split: "row", folder: "Web", panes: [{ id: "pg", session: "pane:pg", kind: PAGE }, { id: "p", session: "a" }] }], shown: "t", focus: null };
  eq(folded(kept(old, old)), ["Web: pg", "-: a"], "a file that broke the rule is mended as it is read");
});

test("a new tab never lands in a place", () => {
  const l = inWeb(withPlace());
  const other: Lay = { ...l, tabs: [...l.tabs, { id: "x", split: "row", folder: "Web", panes: [{ id: "q", session: "pane:q", kind: PAGE }] }], shown: "x", focus: "q" };
  eq(folded(kept(l, other)), ["-: a", "Web: pg", "work: q"], "a second page of its kind");
  const never = kept({ tabs: [], shown: null, focus: null }, { tabs: [{ id: "x", split: "row", folder: "Web", panes: [{ id: "q", session: "pane:q", kind: "notes:pad" }] }], shown: "x", focus: "q" });
  eq(folded(never), ["work: q"], "a place never opened gets no page from another's");
  const once = openPaneIn(l, PAGE, { once: "folder" }, "np", (t) => t.folder, (t) => t.folder === "Web");
  eq(once.pane, "np", "`once` does not find a place's page");
});

test("a folder's rows changed: a rename keeps its tabs, a place that went takes its page", () => {
  const l = withPlace();
  const rows = [{ name: "work" }, { name: "Web", view: PAGE }];
  eq(folded(followFolders(l, rows, [{ name: "work" }, { name: "Docs", view: PAGE }])), ["-: a", "Docs: pg"], "renamed");
  eq(folded(followFolders(l, rows, [{ name: "work" }])), ["-: a"], "deleted");
  eq(followFolders(l, rows, [...rows].reverse()) === l, true, "moved in the list: nothing");
  eq(followFolders(l, rows, [{ name: "work", workspace: true }]) === l, true, "a repository's list over it deletes nothing");
});

test("a place's copy says so, and desk names what fills it", () => {
  const l = withPlace();
  eq(copiesOf(l.tabs, () => [], (t) => t.folder === "Web"), [{ key: "web:page@pg", ext: "web", pane: "page", id: "pg", place: true }], "the panes post");
  const d = deskOf({ lay: l, folders: [{ name: "work" }, { name: "Web", view: PAGE }], folderOf: { "pg/tab": "Web" }, front: "work", sessions: [], local: "local" });
  eq(d.folders, [{ id: "work", name: "work", dir: "", machine: "local", tabs: [] }, { id: "Web", name: "Web", dir: "", machine: "local", tabs: ["pg/tab"], view: PAGE }], "view on a place only");
});
