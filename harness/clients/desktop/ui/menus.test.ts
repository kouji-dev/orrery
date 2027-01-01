// The menus' pure logic under node, no dependency: `node --test harness/clients/desktop/ui/menus.test.ts` (node
// 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { MENUS, REPO_OFF, agents, caretMenu, closeAsks, closeSet, folderMenu, move, overflowMenu, paneTabMenu, placeMenu, sessionMenu, sessionsWord, setAdded, tabAdded, tabMenu, type Added, type Entry, type Item } from "./menus.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
};
const items = (l: Entry[]) => l.filter((e): e is Item => e !== "sep");
const off = (l: Entry[]) => items(l).filter((e) => e.disabled).map((e) => e.id);
const ids = (l: Entry[]) => items(l).map((e) => e.id);
const shell = () => sessionMenu({ folder: "pay", folders: ["pay", "infra"], stopped: true });

test("menus: every item leads with an icon and a label, a submenu's too", () => {
  const s = shell();
  for (const l of [s, items(s)[5].sub!, folderMenu(), caretMenu(), tabMenu(0, 1), paneTabMenu()])
    for (const e of items(l)) if (!e.icon || !e.label) throw new Error(`no icon or label: ${e.id}`);
});

test("menus: a session's items by its state; the folder it is in checked", () => {
  const s = shell();
  eq(items(items(s)[5].sub!).map((e) => [e.id, !!e.checked]), [["move:pay", true], ["move:infra", false], ["move-new", false]], "the folder it is in, checked");
  eq(ids(s), ["open", "beside", "rename", "line", "edit", "move", "start", "delete"], "a stopped shell: Start, no Continue");
  eq(ids(sessionMenu({ folders: [], stopped: true, canContinue: true })).slice(6), ["start", "continue", "delete"], "a stopped agent that can continue");
  eq(ids(sessionMenu({ folders: [], stopped: false, canContinue: true })).slice(6), ["stop", "delete"], "a running one: Stop");
  const away = [true, false].map((stopped) => items(sessionMenu({ folders: [], stopped, canContinue: true, away: "devbox" })));
  eq(away.map(ids).map((l) => l.slice(6)), [["reconnect", "start", "continue", "delete"], ["reconnect", "stop", "delete"]], "its machine away: Reconnect first");
  eq(away.map(off), [["start", "continue"], ["stop"]], "and what needs the machine is off");
  eq([items(s).at(-1)!.label, items(s).at(-1)!.danger, items(folderMenu()).at(-1)!.danger, items(s)[2].keys], ["Delete session…", true, true, "F2"], "the removing items in the error colour; Rename's key");
  eq([off(s), items(s)[3].label, items(s)[3].icon], [[], "Description…", "chat"], "a session of the person's own: its line can be written");
  const repos = items(sessionMenu({ folders: [], stopped: true, workspace: true }));
  eq([off(repos), repos[3].keys], [["line"], REPO_OFF], "a repository's session: Description… off, with the reason");
  const agent = (a?: { first: boolean; why?: string }) => items(sessionMenu({ folders: [], stopped: false, agent: a })).filter((e) => e.id === "write").map((e) => [e.label, e.icon, !!e.disabled, e.keys]);
  eq([agent(), agent({ first: true }), agent({ first: false }), agent({ first: false, why: "not running" })], [[], [["Describe it with your agent…", "bot", false, undefined]], [["Describe it with your agent", "bot", false, undefined]], [["Describe it with your agent", "bot", true, "not running"]]], "the person's agent: no item without one, … before the first yes, the reason when it cannot");
  eq(ids(sessionMenu({ folders: [], stopped: false, agent: { first: true } })).slice(3, 5), ["line", "write"], "after Description…");
});

test("menus: the overflow lists every tab, its icon, the shown one checked", () => {
  const over = items(overflowMenu([{ id: "a", name: "a", kind: "session" }, { id: "f", name: "x.ts", kind: "file" }, { id: "g", name: "Git graph", kind: "view" }], "f"));
  eq(over.map((e) => [e.id, e.icon, !!e.checked]), [["a", "terminal", false], ["f", "file", true], ["g", "panel", false]], "the overflow: every tab, its icon, the shown checked");
  const every = items(overflowMenu([{ id: "pay", name: "pay", kind: "pinned" }, { id: "infra", name: "infra", kind: "folder" }], "infra"));
  eq(every.map((e) => [e.id, e.icon, !!e.checked]), [["pay", "pin", false], ["infra", "folder", true]], "Every folder: a pinned one has the pin as its icon");
  eq(items(overflowMenu([{ id: "Browser", name: "Browser", kind: "pinned", icon: "globe" }], null))[0].icon, "globe", "a place has its extension's");
});

test("menus: a folder's items, pinned or not; Delete off with `unpin first` while it is pinned", () => {
  eq(ids(folderMenu("pay")), ["new-here", "rename", "describe", "pin", "dedupe", "delete"], "not pinned: Pin");
  const pinned = folderMenu("pay", { pinned: true });
  eq(ids(folderMenu("pay", { pinned: false })), ids(folderMenu("pay")), "pinned false is not pinned");
  eq(ids(pinned), ["new-here", "rename", "describe", "unpin", "dedupe", "delete"], "pinned: Unpin in Pin's place, and no item that closes");
  const find = (l: Entry[], id: string) => items(l).find((e) => e.id === id)!;
  eq([find(folderMenu("pay"), "pin").label, find(folderMenu("pay"), "pin").icon, find(pinned, "unpin").label, find(pinned, "unpin").icon], ["Pin", "pin", "Unpin", "pin"], "their words and icons");
  eq(off(folderMenu("pay")), [], "not pinned: every item can be chosen");
  eq(off(pinned), ["delete"], "pinned: Delete folder is off");
  eq([find(pinned, "delete").keys, find(pinned, "delete").danger, find(folderMenu("pay"), "delete").keys], ["unpin first", true, undefined], "and says why at its right");
  for (const e of items(pinned)) if (!e.icon || !e.label) throw new Error(`no icon or label: ${e.id}`);
  // A folder a repository's file sets: the window cannot change that list, so Pin and Description… are off and say why.
  const theirs = folderMenu("pay", { workspace: true });
  eq([off(theirs), find(theirs, "pin").keys, find(theirs, "describe").keys, REPO_OFF], [["describe", "pin"], "set by the repository", "set by the repository", "set by the repository"], "a repository's folder: Pin and Description… off, with the reason");
  eq([find(folderMenu("pay"), "describe").label, find(folderMenu("pay"), "describe").icon], ["Description…", "chat"], "its words and icon");
  eq(find(folderMenu("pay"), "pin").keys, undefined, "a folder of the person's own: no dim text on Pin");
});

test("a place offers Turn off when it is the only one, Delete when there are more", () => {
  const seen = (l: Entry[]) => l.map((e) => (e === "sep" ? e : [e.label, e.icon, e.keys, !!e.disabled]));
  eq(seen(placeMenu({ title: "Browser", only: true, pinned: true })), [["Rename", "rename", "F2", false], ["Unpin", "pin", undefined, false], "sep", ["Turn off Browser", "x-circle", undefined, false]], "the only one: nothing about sessions, and no Delete");
  eq(seen(placeMenu({ title: "Browser", only: false, pinned: true })).at(-1), ["Delete folder", "trash", "unpin first", true], "one of two, pinned");
  eq([ids(placeMenu({ title: "Browser", only: false })), off(placeMenu({ title: "Browser", only: false }))], [["rename", "pin", "delete"], []], "one of two, not pinned");
});

test("menus: a folder's description by the person's agent, only while one here can be asked", () => {
  const two = (f: Parameters<typeof folderMenu>[1]) => items(folderMenu("pay", f)).filter((e) => e.id === "write" || e.id === "lines").map((e) => [e.label, e.icon, !!e.disabled, e.keys, !!e.checked]);
  eq(two({}), [], "no agent here can: no item");
  eq(two({ agent: { first: true, off: false, own: false } }), [["Describe it with your agent…", "bot", false, undefined, false]], "before the first yes: the press asks, and there is nothing to turn off");
  eq(ids(folderMenu("pay", { agent: { first: false, off: false, own: false } })), ["new-here", "rename", "describe", "write", "lines", "pin", "dedupe", "delete"], "after Description…");
  eq(two({ agent: { first: false, off: false, own: false } }), [["Describe it with your agent", "bot", false, undefined, false], ["Descriptions by your agent", "refresh", false, undefined, true]], "on");
  eq(two({ agent: { first: false, off: true, own: false } }), [["Describe it with your agent", "bot", true, "off here", false], ["Descriptions by your agent", "refresh", false, undefined, false]], "off for this folder");
  eq(two({ agent: { first: false, off: false, own: true } })[0], ["Describe it with your agent", "bot", true, "you described it", false], "a written line would not show");
  eq(two({ workspace: true, agent: { first: false, off: false, own: false } }), [["Describe it with your agent", "bot", true, REPO_OFF, false], ["Descriptions by your agent", "refresh", true, REPO_OFF, true]], "a repository's folder");
});

test("menus: a tab's items that are off, and the tabs each close takes", () => {
  eq(off(tabMenu(0, 1)), ["close-others", "close-right", "move-left", "move-right"], "one tab");
  eq(off(tabMenu(1, 3)), [], "middle tab");
  eq(off(tabMenu(2, 3)), ["close-right", "move-right"], "last tab");
  eq(closeSet(4, 1, "others"), [3, 2, 0], "others, last first");
  eq(closeSet(4, 1, "right"), [3, 2], "to the right");
  eq(closeSet(4, 3, "right"), [], "nothing right of the last");
});

test("menus: moving a tab; the shown one follows", () => {
  eq(move(["a", "b", "c"], 0, 0, 1), { list: ["b", "a", "c"], active: 1 }, "the shown tab follows its move");
  eq(move(["a", "b", "c"], 1, 0, 1), { list: ["b", "a", "c"], active: 0 }, "the neighbour shown stays shown");
  eq(move(["a", "b", "c"], 2, 0, 1)!.active, 2, "another tab shown: unmoved");
  eq(move(["a", "b"], 0, 0, -1), null, "no move past the start");
  eq(move(["a", "b"], 0, 1, 1), null, "no move past the end");
});

test("menus: plurals, and who asks before closing", () => {
  eq([agents(1), agents(3), sessionsWord(1), sessionsWord(0)], ["1 agent", "3 agents", "1 session", "0 sessions"], "plural");
  eq([closeAsks("agent", "working"), closeAsks("agent", "idle"), closeAsks("orrery", "working"), closeAsks("view", "running")], [true, false, true, false], "who asks first");
});

test("menus: named menus, the added group last under one rule, input from the subject", () => {
  // Decision 0190.
  eq(Object.keys(MENUS), ["app.session", "app.folder", "app.tab", "app.pane-tab", "app.overflow", "app.caret"], "the six app menus");
  const pr = (o: Partial<Added>): Added => ({ menu: "app.folder", ext: "pr", extTitle: "Pull requests", title: "Open its pull requests", icon: "git", action: "pr.prs", input: ["folder"], ...o });
  setAdded([pr({}), pr({ title: "About", icon: "", action: "pr.about", input: [] }), pr({ menu: "app.caret", action: "pr.about", input: [] }), pr({ menu: "app.tab", action: "pr.rs", when: "rs", input: [] })], []);
  try {
    const f = folderMenu("infra");
    eq(ids(f).slice(-2), ["added:0", "added:1"], "the added items last");
    eq(f[f.length - 3], "sep", "under one rule");
    eq(items(f).slice(-2).map((e) => [e.label, e.icon, e.run!.input]), [["Open its pull requests", "git", { folder: "infra" }], ["About", "puzzle", {}]], "icon then text; a missing icon is a generic one; input from the subject");
    eq(ids(folderMenu()), ["new-here", "rename", "describe", "pin", "dedupe", "delete"], "no folder given: the owner's items alone");
    eq(ids(folderMenu("infra", { pinned: true })).slice(-3), ["delete", "added:0", "added:1"], "a pinned folder keeps what extensions add");
    eq(ids(caretMenu()), ["shell", "folder", "added:0"], "the caret's");
    eq(ids(paneTabMenu()), ["hide", "reload"], "nothing added: no rule");
    eq(paneTabMenu().includes("sep"), false, "nothing added: no rule");
    eq(ids(tabAdded({ tab: "t1", name: "x.rs", kind: "view" })), ["added:0"], "`when` holds for a .rs");
    eq(tabAdded({ tab: "t1", name: "x.ts", kind: "view" }), [], "`when` holds not");
    setAdded(null, ["pr"]);
    eq([items(folderMenu("infra")).at(-1)!.keys, items(folderMenu("infra")).at(-1)!.dim, items(folderMenu("infra")).at(-1)!.run!.stopped], ["stopped", true, true], "a stopped extension's item says so");
  } finally {
    setAdded([], []);
  }
});
