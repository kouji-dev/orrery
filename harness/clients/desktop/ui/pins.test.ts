// The top bar's order and what fits in it under node, no dependency: `node --test harness/clients/desktop/ui/pins.test.ts`
// (node 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node's own module
import { readFileSync } from "node:fs";
// @ts-ignore node resolves the .ts file itself
import { drawnOf, groupByFolder, groupsOf, inOrder, ofSessions, pinnedDrawn, pinnedStays, stripFit } from "./pins.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} is not ${JSON.stringify(b)}`);
};
const names = (l: { name: string }[]) => l.map((f) => f.name);

test("pins: pinned folders, then places, then the others, each in the file's order", () => {
  type F = { name: string; pinned?: boolean; view?: string };
  const file: F[] = [{ name: "a" }, { name: "Docs", view: "web:page" }, { name: "b", pinned: true }, { name: "Web", view: "web:page", pinned: true }, { name: "c", pinned: false }, { name: "d", pinned: true }];
  eq(names(inOrder(file)), ["b", "d", "Web", "Docs", "a", "c"], "a pinned place is first of the places, never among the pinned folders");
  eq(names(file)[0], "a", "the list given is not changed");
  const seen = (l: F[], named = true) => groupsOf(inOrder(l), named).map((g) => [g.name, ...names(g.folders)]);
  eq(seen(file), [["Pinned", "b", "d"], ["Apps", "Web", "Docs"], ["Others", "a", "c"]], "the groups");
  eq(seen([{ name: "a" }, { name: "b" }], false), [["", "a", "b"]], "nothing pinned and no place: the list as it was, no name");
  eq(seen([{ name: "a" }]), [["Others", "a"]], "a group with no row has no name; Others keeps its own while a filter hides the rest");
  eq([seen([]), seen([], false)], [[], []], "no folder");
});

test("pins: a room for every tab draws them all at full width", () => {
  eq(stripFit(2000, 3, 6, 0), { crowded: false, pinned: 3, rest: 6, start: 0 }, "room 2000, 3 pinned, 6 others");
  eq(stripFit(864, 3, 6, 4), { crowded: false, pinned: 3, rest: 6, start: 0 }, "exactly enough: not crowded, and nothing scrolled");
  eq(stripFit(0, 3, 6, 0).crowded, false, "not measured yet: everything");
  eq(stripFit(500, 0, 0, 0), { crowded: false, pinned: 0, rest: 0, start: 0 }, "no folder open");
});

test("pins: a crowded bar keeps the pinned tabs, small, and scrolls the others", () => {
  eq(stripFit(500, 3, 6, 0), { crowded: true, pinned: 3, rest: 3, start: 0 }, "room 500, 3 pinned, 6 others: 6 of 9");
  eq(stripFit(300, 8, 2, 0), { crowded: true, pinned: 3, rest: 1, start: 0 }, "room 300, 8 pinned, 2 others: 3 and 1, 6 in the list");
  eq(stripFit(500, 3, 6, 2).start, 2, "the others from `first`");
  eq(stripFit(500, 3, 6, 99).start, 3, "`first` past the end: the last ones");
  eq(stripFit(500, 3, 6, -4).start, 0, "`first` before the start");
  eq(stripFit(500, 0, 9, 0), { crowded: true, pinned: 0, rest: 4, start: 0 }, "none pinned: as before pins, 4 of 9");
  eq(stripFit(500, 12, 0, 0), { crowded: true, pinned: 9, rest: 0, start: 0 }, "all pinned: as many small ones as fit");
  eq(stripFit(60, 4, 0, 0).pinned, 1, "all pinned, almost no room: one all the same");
  eq(stripFit(60, 4, 3, 0), { crowded: true, pinned: 0, rest: 1, start: 0 }, "almost no room: one of the others, the pinned in the list");
  const many = stripFit(1280, 1000, 0, 0);
  eq([many.crowded, many.pinned], [true, 25], "1,000 pinned: the bar draws what fits");
});

test("pins: the pinned one in front is always drawn", () => {
  const pinned = ["a", "b", "c", "d", "e"];
  eq(pinnedDrawn(pinned, 3, "b"), ["a", "b", "c"], "in front and among the first: as they are");
  eq(pinnedDrawn(pinned, 3, "e"), ["a", "b", "e"], "in front and past them: the last pinned place");
  eq(pinnedDrawn(pinned, 3, "zeta"), ["a", "b", "c"], "an unpinned folder in front changes nothing");
  eq(pinnedDrawn(pinned, 3, null), ["a", "b", "c"], "no folder in front");
  eq(pinnedDrawn(pinned, 0, "e"), [], "no pinned place: it is in the list");
  eq(pinnedDrawn(pinned, 9, "e"), pinned, "room for all");
});

// One sentence in two copies (the shell says it before it hides anything, the host when it refuses): the host's is read
// from its source, so a change there fails here.
test("pins: a close of a pinned folder says the host's own words", () => {
  // @ts-ignore node's URL and import.meta.url: the shell's tsconfig has no node types
  const rs: string = readFileSync(new URL("../../app/src/sessions.rs", import.meta.url), "utf8");
  const said = [...rs.matchAll(/"(`\{name\}` is pinned, so its tab stays[^"\n]*)"/g)].map((m) => m[1]);
  eq(said.length, 1, "the host's refusal of a close, found once in sessions.rs");
  eq(pinnedStays("payments"), said[0].replace("{name}", "payments"), "the same words as the host's");
});

test("pins: each folder's sessions in the list's order, and each session's folder", () => {
  const folders = [{ name: "home" }, { name: "pay" }, { name: "infra" }];
  const s = (name: string, folder?: string) => ({ name, folder });
  const list = [s("a", "pay"), s("loose"), s("b", "infra"), s("c", "pay"), s("gone", "deleted"), s("a", "infra")];
  const g = groupByFolder(folders, list);
  const names = (f: string) => (g.rows.get(f) ?? []).map((x) => x.name);
  eq([names("home"), names("pay"), names("infra")], [["loose", "gone"], ["a", "c", "a"], ["b"]], "each folder's, in the list's order; no folder or one that is gone: the first");
  eq(["a", "loose", "gone", "b"].map((n) => g.of.get(n)), ["pay", "home", "home", "infra"], "a session's folder; two of one name go where the first does");
  eq([g.of.get("nobody"), g.first], [undefined, "home"], "a name that is no session's: the first folder, the caller's to give");
  eq(g.rows.get("pay")![2], list[5], "the rows are the list's own objects");
  // What it replaces: a filter of every session by a look-up of its name, per folder.
  const folderOf = (name: string) => {
    const f = list.find((x) => x.name === name)?.folder;
    return f && folders.some((x) => x.name === f) ? f : (folders[0]?.name ?? "");
  };
  for (const f of folders) eq(g.rows.get(f.name) ?? [], list.filter((x) => folderOf(x.name) === f.name), `${f.name}: the same as the filter`);
  const none = groupByFolder([], [s("a", "pay"), s("b")]);
  eq([none.first, [...none.rows.keys()], none.rows.get("")!.length], ["", [""], 2], "no folder at all: every session under no name");
  eq([...groupByFolder(folders, []).rows.keys()], [], "no session: no entry");
});

const mixed = [{ name: "Web", view: "web:page", pinned: true }, { name: "work" }, { name: "Notes", view: "notes:pad" }];

test("a place is never the folder of a session", () => {
  const g = groupByFolder(mixed, [{ name: "a", folder: "Web" }, { name: "b" }, { name: "c", folder: "work" }]);
  eq([g.first, [...g.of], g.rows.get("work")?.length, g.rows.has("Web")], ["work", [["a", "work"], ["b", "work"], ["c", "work"]], 3, false], "a session that names a place, or no folder, is in the first one of sessions");
  eq(names(ofSessions(mixed)), ["work"], "the folders a session can be in");
  eq(groupByFolder([mixed[0]], []).first, "", "places alone: no folder of sessions");
});

test("a hidden place is not listed", () => {
  eq(names(drawnOf(mixed, new Set(["web:page"]))), ["Web", "work"], "Notes does not run");
  eq(names(drawnOf(mixed, new Set())), ["work"], "none runs");
  eq(names(drawnOf(mixed, null)), ["Web", "work", "Notes"], "not known yet: nothing hidden");
});
