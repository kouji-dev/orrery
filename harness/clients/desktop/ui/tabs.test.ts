// The tabs' and panes' moves under node, no dependency: `node --test harness/clients/desktop/ui/tabs.test.ts` (node
// 22.18+ strips the types). `tabs.ts` makes these moves on its signals; they live in `arrange.ts`, which imports nothing.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { WEB_PAGE, actionsOn, besideIn, closeItemIn, closeOthersIn, closePaneIn, closeRightIn, closeTabIn, copiesOf, deskOf, dropIn, findPanesIn, followIn, fromSaved, isAddress, movePaneIn, openIn, openItemIn, openPaneIn, paneKind, paneName, renameIn, reorderIn, rereadIn, selfOf, setPaneIn, showItemIn, splitIn, swapIn, tabName, toNewTabIn, toSaved, viewIn, whenHolds, type Lay, type Pane } from "./arrange.ts";
// @ts-ignore node resolves the .ts file itself
import { LOCAL } from "../../app/ui/machine.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
};
let n = 0;
const fresh = () => `i${++n}`;
const empty: Lay = { tabs: [], shown: null, focus: null };
const sessionsOf = (l: Lay) => l.tabs.map((t) => (t.view ? `view:${t.view.key}` : t.panes.map((p) => p.session).join(t.split === "row" ? "|" : "/")));
const shownOf = (l: Lay) => sessionsOf(l)[l.tabs.findIndex((t) => t.id === l.shown)];
const focusOf = (l: Lay) => l.tabs.flatMap((t) => t.panes).find((p) => p.id === l.focus)?.session ?? null;
const ok = (r: Lay | string): Lay => {
  if (typeof r === "string") throw new Error(r);
  return r;
};
const shape = (x: Lay) => x.tabs.map((t) => t.panes.map((p) => (p.kind === WEB_PAGE ? `web(${p.state ?? ""})` : p.session)).join("|"));
const kinds = (x: Lay) => x.tabs.map((t) => t.panes.map(paneKind).join("|"));
const pn = (x: Lay, pane: string) => x.tabs.flatMap((t) => t.panes).find((p) => p.id === pane)!;
const ids = (x: Lay, pane: string) => {
  const p = pn(x, pane);
  return [p.items?.map((i) => i.id), p.item];
};

/** The moves of the first case, checked by `check`; the layout at the end: `z`, then the group `work` (e/a/b, a column). */
function worked(check: typeof eq): Lay {
  let l = openIn(empty, "a", fresh);
  l = openIn(l, "b", fresh);
  check(sessionsOf(l), ["a", "b"], "a press opens its own tab, nothing replaced");
  check(shownOf(l), "b", "the new one shows");
  l = openIn(l, "a", fresh);
  check([sessionsOf(l).length, shownOf(l)], [2, "a"], "an open session's tab shows");
  l = ok(besideIn(l, "c", fresh));
  check(sessionsOf(l), ["a|c", "b"], "beside the focused pane");
  l = ok(besideIn(l, "b", fresh));
  check(sessionsOf(l), ["a|c|b"], "a session shown elsewhere moves; its emptied tab goes");
  check(typeof besideIn(l, "d", fresh), "string", "three at most");
  l = closePaneIn(l, l.tabs[0].panes[1].id);
  check([sessionsOf(l), focusOf(l)], [["a|b"], "b"], "a pane closes; the neighbour has the keys");
  check(typeof splitIn(l, l.tabs[0].panes[0].id, "column", "d", fresh), "string", "one way per group");
  l = toNewTabIn(l, l.tabs[0].panes[1].id, fresh);
  check([sessionsOf(l), shownOf(l)], [["a", "b"], "b"], "a pane to a new tab, right of its group");
  l = ok(splitIn(l, l.tabs[0].panes[0].id, "column", "d", fresh));
  check(sessionsOf(l), ["a/d", "b"], "split down");
  l = ok(dropIn(l, { tab: l.tabs[1].id }, l.tabs[0].panes[0].id, "top", fresh));
  check(sessionsOf(l), ["b/a/d"], "a tab dropped on a pane's top joins above it");
  l = swapIn(l, l.tabs[0].panes[0].id, "d");
  check(sessionsOf(l), ["d/a/b"], "swap with the pane that showed it");
  l = swapIn(l, l.tabs[0].panes[0].id, "e");
  check(sessionsOf(l), ["e/a/b"], "a session in no pane takes the pane's place");
  l = renameIn(l, l.tabs[0].id, "work");
  check(tabName(l.tabs[0]), "work", "renamed");
  check(tabName(renameIn(l, l.tabs[0].id, " ").tabs[0]), "e +2", "first +N");
  l = openIn(l, "z", fresh);
  l = reorderIn(l, l.tabs[1].id, l.tabs[0].id);
  check(sessionsOf(l), ["z", "e/a/b"], "reorder");
  return l;
}
const quiet = () => {};

test("Tabs: open, beside, split, swap, close a pane, to a new tab, drop, rename, reorder", () => {
  worked(eq);
});

test("Tabs: close to the right, others, the shown one; a rename and a delete followed", () => {
  const l = worked(quiet);
  eq(sessionsOf(closeRightIn(l, l.tabs[0].id)), ["z"], "close to the right");
  eq(sessionsOf(closeOthersIn(l, l.tabs[1].id)), ["e/a/b"], "close others");
  const c = closeTabIn(l, l.tabs[0].id);
  eq([sessionsOf(c), shownOf(c)], [["e/a/b"], "e/a/b"], "close the shown tab: its neighbour shows");
  eq(sessionsOf(followIn(l, ["a", "b", "e", "z"], ["a", "b2", "e", "z"])), ["z", "e/a/b2"], "a rename follows");
  eq(sessionsOf(followIn(l, ["a", "b", "e", "z"], ["b", "e"])), ["e/b"], "deleted sessions' panes go");
});

test("Tabs: saved and read back; an old file tab is a Files pane", () => {
  const saved = toSaved(worked(quiet));
  eq(saved[1], { name: "work", split: "column", panes: ["e", "a", "b"] }, "saved group");
  eq(saved[0], { panes: ["z"], shown: true }, "saved shown");
  // An old `file = …` tab (before decision 0184) reads as a Files pane holding that file; it is saved as one.
  const back = fromSaved([...saved, { file: "C:/x/retry.ts", from: "e" }], ["e", "b", "z"], fresh);
  const fp = back.tabs[2].panes[0];
  eq([sessionsOf(back).slice(0, 2), shownOf(back), focusOf(back)], [["z", "e/b"], "z", "z"], "restored; a gone session dropped");
  eq([back.tabs[2].panes.length, fp.kind, fp.items, fp.item], [1, "files:editor", [{ id: "C:/x/retry.ts", title: "retry.ts" }], "C:/x/retry.ts"], "an old file tab: a Files pane with its item");
  eq(toSaved(back)[2], { panes: ["files:editor"], items: { "files:editor": ["C:/x/retry.ts"] }, item: { "files:editor": "C:/x/retry.ts" } }, "never written back as a file tab");
  eq(sessionsOf(fromSaved([{ panes: ["gone"] }, { panes: ["a"], shown: true }], ["a"], fresh)), ["a"], "a tab of a gone session is dropped");
});

test("Tabs: a view's tab, once, never in a group, saved by its key (audit A20)", () => {
  const l = worked(quiet);
  let v = viewIn(l, "git-graph:graph", "Git graph", fresh);
  v = openIn(v, "z", fresh);
  v = viewIn(v, "git-graph:graph", "Git graph", fresh);
  eq([sessionsOf(v).filter((x) => x.startsWith("view:")).length, shownOf(v), v.focus, tabName(v.tabs.at(-1)!)], [1, "view:git-graph:graph", null, "Git graph"], "a view tab, once, shown with no pane focused");
  eq(typeof dropIn(v, { tab: v.tabs.at(-1)!.id }, v.tabs[0].panes[0].id, "left", fresh), "string", "a view is never in a group");
  eq(sessionsOf(ok(besideIn(v, "q", fresh))).at(-1), "q", "beside a view tab: its own tab");
  eq([toSaved(v).length, toSaved(v).at(-1)], [l.tabs.length + 1, { view: "git-graph:graph", shown: true }], "a view tab is saved by its key");
  eq(sessionsOf(closeTabIn(v, v.tabs.at(-1)!.id)), sessionsOf(l), "closed");
});

test("Tabs: web pages, the Browser extension's pane, its address its state", () => {
  // Decision 0184 §9; a bare address saved before is one.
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
});

test("Tabs: a bare address saved before decision 0184 is a web page at it", () => {
  // A file of this computer too (decision 0181).
  eq(["http://a", "https://a/b", "/Users/me/a.html", "~/site", "C:\\site\\i.html", "c:/site", "file:///C:/a"].map(isAddress), [true, true, true, true, true, true, true], "bare addresses");
  eq(["localhost:3000", "browser:page", "files:editor x", "~me", "site/index.html", "C:site", "a"].map(isAddress), [false, false, false, false, false, false, false], "not bare addresses");
  const restored = fromSaved([{ panes: ["a", "file:///C:/site/index.html", "http://localhost:5173/"] }], ["a"], fresh);
  eq([shape(restored), toSaved(restored)[0].panes], [["a|web(file:///C:/site/index.html)|web(http://localhost:5173/)"], ["a", "browser:page file:///C:/site/index.html", "browser:page http://localhost:5173/"]], "an old bare address is a web page again, and saved as one");
});

test("Tabs: extension panes opened once per tab or per folder", () => {
  // Decision 0184 §2, §3, §5, §8.
  const fold = (x: Lay, i: number, folder: string): Lay => ({ ...x, tabs: x.tabs.map((t, k) => (k === i ? { ...t, folder } : t)) });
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
});

test("Tabs: an extension pane beside, by the n + 1 rule, or in a tab of its own", () => {
  const plain = openIn(empty, "a", fresh);
  const ed = openPaneIn(plain, "files:editor", { once: "tab", items: true }, "ed");
  const term = ed.lay.tabs[0].panes[0].id;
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
});

/** A Files pane `tr` holding x1, x2, x3, x3 shown. */
const trio = () => ["x1", "x2", "x3"].reduce((x, id) => openItemIn(x, "files:editor", { id, title: id }, { once: "tab" }, "tr").lay, openIn(empty, "a", fresh));

test("Tabs: items opened once, closed with the shown one handing over; the last closes the pane", () => {
  const plain = openIn(empty, "a", fresh);
  const it = openItemIn(openItemIn(plain, "files:editor", { id: "src/a.ts", title: "a.ts" }, { once: "tab" }, "ii").lay, "files:editor", { id: "src/b.ts", title: "b.ts" }, { once: "tab" }, "zz");
  eq([kinds(it.lay), ids(it.lay, "ii")], [["terminal|files:editor"], [["src/a.ts", "src/b.ts"], "src/b.ts"]], "an item opened in a pane; the next one is shown");
  const twice = openItemIn(it.lay, "files:editor", { id: "src/a.ts", title: "A.ts", icon: "file-type", dirty: true, props: { x: 1 } }, { once: "tab" }, "zz");
  eq([twice.pane, pn(twice.lay, "ii").items, pn(twice.lay, "ii").item], ["ii", [{ id: "src/a.ts", title: "A.ts", icon: "file-type", props: { x: 1 } }, { id: "src/b.ts", title: "b.ts" }], "src/a.ts"], "an item open twice: shown and updated, not added again");
  const t3 = trio();
  const close = (shown: string, gone: string) => ids(closeItemIn(showItemIn(t3, "tr", shown), "tr", gone), "tr");
  eq([close("x1", "x1"), close("x3", "x3"), close("x2", "x2"), close("x3", "x1")], [[["x2", "x3"], "x2"], [["x1", "x2"], "x2"], [["x1", "x3"], "x3"], [["x2", "x3"], "x3"]], "closing the shown item: its right neighbour shows, else its left; another item closed: the shown stays");
  const solo = openItemIn(openIn(empty, "a", fresh), "files:editor", { id: "q", title: "q" }, { where: "tab" }, "solo");
  eq([kinds(solo.lay).length, kinds(closeItemIn(solo.lay, "solo", "q"))], [2, ["terminal"]], "the last item closed: its pane closes, and its tab with it");
});

test("Tabs: what a view sets of its pane, and the panes it finds", () => {
  const t3 = trio();
  const set = setPaneIn(t3, "tr", { title: "Notes", icon: "pad", badge: "2", state: "rev 3" });
  eq([pn(set, "tr").title, pn(set, "tr").icon, pn(set, "tr").badge, pn(set, "tr").state], ["Notes", "pad", "2", "rev 3"], "a pane's title, icon, badge and state");
  const wp: Pane = { id: "w", session: "pane:w", kind: WEB_PAGE, state: "http://x" };
  eq([paneKind(wp), paneKind(t3.tabs[0].panes[0]), paneKind(pn(t3, "tr")), paneName(pn(t3, "tr")), paneName(pn(set, "tr"))], ["browser:page", "terminal", "files:editor", "files:editor", "Notes"], "a pane's kind and name");
  eq([findPanesIn(t3, { kind: "files:editor" }).map((p) => p.id), findPanesIn(t3, {}).length, findPanesIn(t3, { kind: "files:editor", tab: "nope" }).length, findPanesIn(t3, { kind: "terminal" }).length], [["tr"], 2, 0, 1], "panes by kind and by tab");
});

test("Tabs: an extension pane saved as its kind and state, its items by kind; read back the same", () => {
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
});

// ── The desk views read (decision 0184 §4), the copies, `when` (§7), moving a pane ──────────────────────────────

/** A terminal `a` with a Files pane `ed` beside it (an item, a state, an icon, a badge), then a Notes pane in its own tab. */
function desk0(): Lay {
  const a = openIn(empty, "a", fresh);
  const ed = openItemIn(a, "files:editor", { id: "src/a.ts", title: "a.ts", dirty: true, props: { secret: 1 } }, { once: "tab", state: "rev 2" }, "ed");
  const l = setPaneIn(ed.lay, "ed", { icon: "file", badge: "1" });
  return openPaneIn(l, "notes:pad", { where: "tab" }, "np").lay;
}

test("Desk: every extension pane's copy, terminals out", () => {
  eq(copiesOf(desk0().tabs), [{ key: "files:editor@ed", ext: "files", pane: "editor", id: "ed" }, { key: "notes:pad@np", ext: "notes", pane: "pad", id: "np" }], "every extension pane of every tab, terminals out");
});

test("Desk: what views read: folders, tabs, panes, sessions; never a pane's state nor an item's props", () => {
  const l = desk0();
  const term = l.tabs[0].panes[0].id;
  const desk = deskOf({
    lay: l,
    folders: [{ name: "/r" }, { name: "/s" }],
    folderOf: { [l.tabs[0].id]: "/r", "np/tab": "/r" },
    front: "/r",
    sessions: [{ name: "a", dir: "/r/x", folder: "/r", running: true, agent: "claude" }],
    local: LOCAL,
  });
  eq(desk.folders, [{ id: "/r", name: "/r", dir: "/r/x", machine: LOCAL, tabs: [l.tabs[0].id, "np/tab"] }, { id: "/s", name: "/s", dir: "", machine: LOCAL, tabs: [] }], "folders: their tabs; a folder's directory is its first session's");
  eq(desk.tabs, [{ id: l.tabs[0].id, folder: "/r", title: "a +1", layout: "row", panes: [term, "ed"], active: false }, { id: "np/tab", folder: "/r", title: "notes:pad", layout: "one", panes: ["np"], active: true }], "tabs: layout, panes, the one in front");
  eq(desk.panes[0], { id: term, tab: l.tabs[0].id, kind: "terminal", title: "a", icon: null, badge: null, session: "a", items: [], item: null, focused: false }, "a terminal pane names its session");
  eq(desk.panes[1], { id: "ed", tab: l.tabs[0].id, kind: "files:editor", title: "files:editor", icon: "file", badge: "1", session: null, items: [{ id: "src/a.ts", title: "a.ts", icon: null, dirty: true }], item: "src/a.ts", focused: false }, "an extension pane: its items without props");
  eq(JSON.stringify(desk).includes("rev 2") || JSON.stringify(desk).includes("secret"), false, "never a pane's state nor an item's props");
  eq([desk.panes[2].focused, desk.folder, desk.tab, desk.sessions[0]], [true, "/r", "np/tab", { id: "a", name: "a", dir: "/r/x", machine: LOCAL, folder: "/r", running: true, agent: "claude" }], "the focused pane, the folder and tab in front, the sessions");
});

test("Desk: a copy reads its own state and items with their props", () => {
  const l = desk0();
  const self = selfOf(l.tabs[0].panes[1], l.tabs[0].id, true);
  eq([self.kind, self.state, self.item, self.items[0].props, self.shown], ["files:editor", "rev 2", "src/a.ts", { secret: 1 }, true], "a copy reads its own state and items with their props");
});

test("Desk: `when` and the actions it keeps", () => {
  const f = { running: true, agent: false, repo: true };
  eq([undefined, "always", "session.running", "session.agent", "folder.repository", "moon.full"].map((w) => whenHolds(w, f)), [true, true, true, false, true, false], "when: the four words; an unknown one is false");
  const acts = [{ id: "g", on: "pane:terminal", when: "always" }, { id: "x", on: "pane:terminal", when: "session.agent" }, { id: "o", on: "files:editor" }];
  eq([actionsOn(acts, "pane:terminal", f).map((x) => x.id), actionsOn(acts, "files:editor", f).map((x) => x.id)], [["g"], ["o"]], "actions by where they go and when they hold");
});

test("Desk: moving a pane to another tab", () => {
  const l = desk0();
  const term = l.tabs[0].panes[0].id;
  const mv = ok(movePaneIn(l, "np", l.tabs[0].id));
  eq([mv.tabs.length, mv.tabs[0].panes.map(paneKind), mv.focus], [1, ["terminal", "files:editor", "notes:pad"], "np"], "moved: its emptied tab goes");
  eq(typeof movePaneIn(mv, term, "nope"), "string", "no such tab");
  const four = openPaneIn(l, "notes:pad", { where: "tab" }, "n2").lay;
  eq(typeof movePaneIn(movePaneIn(four, "np", l.tabs[0].id) as Lay, "n2", l.tabs[0].id), "string", "three at most");
});

test("Unsaved: closing a tab, others, to the right or quitting names the unsaved items of the panes it drops", async () => {
  // @ts-ignore node resolves the .ts file itself
  const { unsavedIn } = await import("./unsaved.ts");
  const files = (id: string, dirty: string[]): Pane => ({ id, session: `pane:${id}`, kind: "files:files", items: [...dirty.map((t) => ({ id: t, title: t, dirty: true })), { id: `${id}-clean`, title: "clean.md" }] });
  const l: Lay = {
    tabs: [
      { id: "t1", split: "row", panes: [{ id: "p1", session: "a" }] },
      { id: "t2", split: "row", panes: [files("p2", ["main.rs"])] },
      { id: "t3", split: "row", panes: [{ id: "p3", session: "b" }, files("p4", ["a.ts", "b.ts"])] },
    ],
    shown: "t1",
    focus: "p1",
  };
  eq(unsavedIn(l, ok(closeTabIn(l, "t1"))), [], "a terminal's tab drops nothing unsaved");
  eq(unsavedIn(l, ok(closeTabIn(l, "t2"))), ["main.rs"], "its own tab: its unsaved file");
  eq(unsavedIn(l, ok(closeOthersIn(l, "t1"))), ["main.rs", "a.ts", "b.ts"], "close others: every other tab's");
  eq(unsavedIn(l, ok(closeRightIn(l, "t2"))), ["a.ts", "b.ts"], "close to the right: the right ones'");
  eq(unsavedIn(l, empty), ["main.rs", "a.ts", "b.ts"], "quitting: all of them");
  eq(unsavedIn(l, "refused"), [], "a refused move drops nothing");
});

test("View tab (UX A23): named after the session in front, moved to another when opened from it", async () => {
  // @ts-ignore node resolves the .ts file itself
  const { viewOnSession } = await import("./unsaved.ts");
  const opened = (l: Lay) => viewOnSession(l, viewIn(l, "review", "Review", fresh), "Review", (s: string) => ({ session: s, machine: s === "web" ? "box" : "here" }));
  const on = (l: Lay) => l.tabs.filter((t) => t.view).map((t) => [t.view!.owner?.session, t.view!.owner?.machine, tabName(t)]);
  const one = opened(ok(openIn(empty, "api", fresh)));
  eq(on(one), [["api", "here", "Review · api"]], "the session in front, in the title");
  const two = opened(ok(openIn(one, "web", fresh)));
  eq(on(two), [["web", "box", "Review · web"]], "still one tab, now on web");
  eq(on(opened(two)), [["web", "box", "Review · web"]], "from the view tab itself: unchanged");
  const back = ok(openIn(two, "api", fresh));
  const pane = { id: "ed", session: "pane:ed", kind: "files:editor", owner: { session: "db", machine: "far" } };
  const files = { ...back, tabs: back.tabs.map((t) => (t.id === back.shown ? { ...t, panes: [...t.panes, pane] } : t)), focus: "ed" };
  eq(on(opened(files)), [["db", "far", "Review · db"]], "from an extension's pane: the session that pane is on");
});

test("Read again after a file that did not read (decision 0200): the file's tabs, on what is open here", () => {
  const known = ["a", "b", "c", "new"];
  const open = fromSaved([{ panes: ["a"] }, { panes: ["b"], shown: true }, { panes: ["files:editor"], folder: "shop", items: { "files:editor": ["x.ts"] } }, { panes: ["c"] }, { panes: ["old"] }, { panes: ["gone"] }], null, fresh);
  open.focus = open.tabs[1].panes[0].id;
  const file = fromSaved([{ panes: ["new"], shown: true }, { name: "Both", split: "row", panes: ["b", "a"] }, { panes: ["files:editor"], folder: "shop", items: { "files:editor": ["y.ts"] } }], known, fresh);
  const { lay, ids } = rereadIn(open, file, [...known, "old"]);
  eq(lay.tabs.map((t) => t.panes.map((p) => p.kind ?? p.session).join("|")), ["new", "b|a", "files:editor", "c", "old"], "the file's order, then what only the window has; a session gone and stopped goes");
  eq(lay.tabs[1].panes.map((p) => p.id), [open.tabs[1].panes[0].id, open.tabs[0].panes[0].id], "a session keeps its pane in another arrangement");
  eq([lay.tabs[2].id, lay.tabs[2].panes[0].id], [open.tabs[2].id, open.tabs[2].panes[0].id], "an extension's pane is not loaded again");
  eq(lay.tabs[2].panes[0].items?.map((i) => i.id), ["x.ts", "y.ts"], "its items, and the file's");
  eq([lay.shown, lay.focus], [lay.tabs[1].id, open.focus], "the pane with the keys keeps them");
  eq(ids[file.tabs[2].id], open.tabs[2].id, "the file's id, by what it became");
  const same = rereadIn(open, fromSaved(toSaved(open), null, fresh), ["a", "b", "c", "old", "gone"]).lay;
  eq([same.tabs.map((t) => t.id), same.shown], [open.tabs.map((t) => t.id), open.shown], "the same file: nothing moves");
  const none = rereadIn(empty, file, known);
  eq([none.lay.tabs.length, none.lay.shown], [3, file.shown], "nothing open here: the file as it is");
});

test("What an extension says is unsaved: a list of names, at most 20", async () => {
  // @ts-ignore node resolves the .ts file itself
  const { namesIn, unsavedLine } = await import("./unsaved.ts");
  eq(namesIn(["a.ts", 7, null, "b.ts"]), ["a.ts", "b.ts"], "texts only");
  for (const odd of [undefined, null, "a.ts", { names: ["a.ts"] }, 3]) eq(namesIn(odd), [], "no list: no name");
  eq(namesIn(Array.from({ length: 50 }, (_, i) => `f${i}`)).length, 20, "capped");
  eq([unsavedLine(["a.ts"]), unsavedLine(["a.ts", "b.ts", "c.ts"])], ["a.ts has unsaved changes.", "a.ts and 2 more have unsaved changes."], "said");
});
