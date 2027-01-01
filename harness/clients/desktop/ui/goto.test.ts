// Go to's pure logic under node, no dependency: `node --test harness/clients/desktop/ui/goto.test.ts` (node 22.18+
// strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { first, folderItem, fuzzy, inFolder, isHead, move, parse, remember, search, segments, sessionItem, sessionItems, type Hit, type Item } from "./goto.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
};
const items: Item[] = [
  { kind: "session", id: "s1", title: "api server", also: ["payments", "~/code/shop"] },
  { kind: "command", id: "c1", title: "New agent" },
  { kind: "command", id: "c2", title: "Extensions" },
  { kind: "file", id: "f1", title: "src/shop.ts" },
  { kind: "folder", id: "p1", title: "shop" },
];

test("Go to: prefixes", () => {
  eq(parse(" >  new"), { only: ["command"], text: "new" }, "prefix >");
  eq(parse("@cl").only, ["session"], "prefix @");
  eq(parse("#shop").only, ["folder"], "prefix #");
  eq(parse("abc").only, null, "plain");
});

test("Go to: fuzzy score and segments", () => {
  eq(fuzzy("xyz", "abc"), null, "no subsequence");
  eq(fuzzy("ABC", "a-b-c")!.hits, [0, 2, 4], "case ignored");
  // Word starts win over the first letters found.
  eq(fuzzy("na", "panel new agent")!.hits, [6, 10], "word starts");
  // The file's own name beats a folder that matches.
  const a = fuzzy("main", "src/main/lib.rs")!.score;
  const b = fuzzy("main", "src/lib/main.rs")!.score;
  if (!(b > a)) throw new Error(`path end: ${b} <= ${a}`);
  // Letters together beat letters apart.
  if (!(fuzzy("ab", "xab")!.score > fuzzy("ab", "xaxb")!.score)) throw new Error("consecutive");
  eq(segments("abc", [1]), [{ text: "a", on: false }, { text: "b", on: true }, { text: "c", on: false }], "segments");
});

test("Go to: groups in order, prefixes narrow, empty query", () => {
  eq(search(items, "shop").filter(isHead).map((r) => r.head), ["Sessions", "Files", "Folders"], "groups in order; a session by its directory");
  eq(search(items, "payments").filter((r) => !isHead(r)).map((r) => (r as Hit).item.id), ["s1"], "a session by its folder");
  eq(search(items, ">ext").filter((r) => !isHead(r)).length, 1, "> commands only");
  eq(search(items, "#").filter((r) => !isHead(r)).length, 1, "# lists every folder");
  eq(search(items, "", ["c2"]).filter((r) => !isHead(r)).map((r) => (r as Hit).item.id), ["s1", "c2", "c1"], "empty: sessions, recent commands first");
});

test("Go to: moves skip heads and stop at the end", () => {
  const rows = search(items, "");
  eq(move(rows, first(rows), 1), 3, "move skips heads");
  eq(move(rows, 3, 1), 4, "move down");
  eq(move(rows, 4, 1), 4, "move stops at the end");
});

test("Go to: recent list and paths in a folder", () => {
  eq(remember(["a", "b"], "b"), ["b", "a"], "remember");
  eq(inFolder("C:\\p\\", "src/a.ts"), "C:\\p\\src\\a.ts", "in a Windows folder");
  eq(inFolder("/p", "src/a.ts"), "/p/src/a.ts", "in a folder");
});

test("Go to: 20 000 paths rank without trouble", () => {
  // A guard on the cheap reject, not a benchmark.
  const many: Item[] = Array.from({ length: 20000 }, (_, i) => ({ kind: "file" as const, id: `f${i}`, title: `src/dir${i % 97}/file${i}.ts` }));
  eq((search(many, "file19999")[1] as Hit).item.id, "f19999", "best of 20 000");
});

test("Go to: a session's row carries its state, and its word matches", () => {
  const it = sessionItem({ name: "api", folder: "shop" }, "~/code/shop", "needs-you");
  eq([it.state, it.sub], ["needs-you", "shop · ~/code/shop"], "state and note");
  const hit = search([it], "needs you").filter((r) => !isHead(r)) as Hit[];
  eq(hit.map((h) => h.item.id), ["session:api"], "found by its state's word");
  const far = sessionItem({ name: "far", folder: "shop" }, "/home/me", "running", "", "", "devbox");
  const found = (q: string) => (search([it, far], q).filter((r) => !isHead(r)) as Hit[]).map((h) => h.item.id);
  eq([far.state, far.away], [undefined, "devbox"], "its machine is away: no state is claimed");
  eq([found("running"), found("not connected"), found("devbox")], [[], ["session:far"], ["session:far"]], "found by what the row says");
  eq(sessionItem({ name: "sh" }, "~", "stopped").sub, "~", "no folder: the directory alone");
  eq(sessionItem({ name: "api", folder: "shop" }, "~/code/shop", "working", "", "Work").sub, "shop · Work · ~/code/shop", "its account after its folder");
});

test("Go to: a session's terminal is the running one of its name, else the last, and each tab is read once", () => {
  const terms = (tabs: { kind: string; name: string; run?: boolean; n: number }[]) =>
    sessionItems([{ name: "api" }, { name: "web" }], tabs, (t: { run?: boolean }) => !!t.run, (s: { name: string }, t?: { n: number }) => ({ kind: "session", id: s.name, title: `${t?.n}` })).map((i: Item) => i.title);
  eq(
    [terms([{ kind: "agent", name: "api", n: 1 }, { kind: "agent", name: "api", run: true, n: 2 }, { kind: "agent", name: "api", n: 3 }, { kind: "view", name: "web", run: true, n: 4 }]), terms([{ kind: "agent", name: "web", n: 1 }, { kind: "agent", name: "web", n: 2 }])],
    [["2", "undefined"], ["undefined", "2"]],
    "running, no view, last",
  );
  let reads = 0;
  const many = Array.from({ length: 1000 }, (_, i) => ({ kind: "agent", get name() { return (reads++, `s${i}`); } }));
  eq(sessionItems(many, many, () => true, (s: { name: string }, t?: { name: string }) => ({ kind: "session", id: "", title: "", sub: t === s ? "" : "another's" })).filter((i: Item) => i.sub).length, 0, "each its own");
  if (reads > 2000) throw new Error(`${reads} names read for 1,000 sessions and 1,000 tabs`);
});

test("Go to: a session is found by its line, a folder by its description", () => {
  const s = sessionItem({ name: "api", folder: "shop" }, "~/code/shop", "working", "Rework refunds");
  eq(s.sub, "Rework refunds · shop · ~/code/shop", "the line first");
  const f = folderItem({ name: "shop", description: "Card payments and refunds" }, "Card payments and refunds", "3 sessions");
  eq([f.sub, folderItem({ name: "misc" }, "No sessions yet", "").sub], ["Card payments and refunds · 3 sessions", "No sessions yet"], "a folder's note");
  const found = (q: string) => (search([s, f], q).filter((r) => !isHead(r)) as Hit[]).map((h) => h.item.id);
  eq([found("rework"), found("card pay"), found("refunds")], [["session:api"], ["folder:shop"], ["session:api", "folder:shop"]], "each by its words");
});
