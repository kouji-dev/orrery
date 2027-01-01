// The rail's data with no drawing, under node: `node --test harness/clients/desktop/ui/raildata.test.ts` (node
// 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { mock, test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { dropFolder, folderLines, keep, matches, sameDrop, short, step, ticker, type Place, type Spot } from "./raildata.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
};

test("Rail: a session's directory against home", () => {
  eq([short(undefined, "C:/Users/me"), short("C:\\Users\\me", "C:/Users/me"), short("c:/users/me/code/pay", "C:\\Users\\me\\"), short("D:/x/", "C:/Users/me"), short("C:/Users/mex", "C:/Users/me")], ["~", "~", "~/code/pay", "D:/x", "C:/Users/mex"], "short");
});

/** The line of one folder holding a session in each of `places` (a directory, or a whole place). */
const lineOf = (places: (string | Place)[], home = "C:/Users/me") => folderLines([{ name: "f" }], new Map([["f", places.map((p) => (typeof p === "string" ? { dir: p } : p))]]), home).get("f");

test("the_folder_its_sessions_share", () => {
  const nas = "\\\\nas\\work";
  eq([lineOf([]), lineOf([{}]), lineOf(["C:\\Users\\me\\code\\pay", "c:/users/ME/code/PAY/"])], ["No sessions yet", "~", "~/code/pay"], "none, the home folder, one folder written two ways");
  eq([lineOf(["C:/Users/me/code/a", "C:/Users/me/code/b/c"]), lineOf(["D:/x/a", "D:/x/b"]), lineOf([`${nas}\\a\\1`, `${nas}\\a\\2`])], ["~/code", "D:/x", "//nas/work/a"], "the folder above them");
  eq([lineOf(["D:/"]), lineOf(["/"], "/home/me")], ["D:/", "/"], "a drive's own folder, the root");
  eq([lineOf(["C:/Users/me/a", "C:/Users/me/b"]), lineOf(["D:/a", "D:/b"]), lineOf(["D:/a", "C:/Users/me/a", "D:/a"]), lineOf(["/srv/a", "/opt/b"], "/home/me"), lineOf([`${nas}\\a`, `${nas}\\b`])], ["In 2 folders", "In 2 folders", "In 2 folders", "In 2 folders", "In 2 folders"], "nothing shared that says something: how many");
  eq([lineOf(["/srv/x/A", "/srv/x/a"], "/home/me"), lineOf(["/home/me/A/x", "/home/me/a/x"], "/home/me")], ["/srv/x", "In 2 folders"], "case tells two folders apart off Windows");
  const mac = (dir: string): Place => ({ dir, machine: "mac-mini" });
  eq([lineOf([mac("/home/me/code/a"), mac("/home/me/code/b")]), lineOf([mac("/home/me/code"), "/home/me/code"], "/home/me")], ["mac-mini · /home/me/code", "In 2 folders"], "another machine is named; two machines share nothing");
  const tree = (dir: string): Place => ({ dir, worktree: true });
  eq([lineOf(["C:/Users/me/code/pay", tree("C:/wt/pay/fix")]), lineOf([tree("C:/wt/pay/fix"), tree("C:/wt/pay/new")])], ["~/code/pay", "C:/wt/pay"], "a worktree does not count beside the repository");
  eq([...folderLines([{ name: "pay", description: "Card payments" }, { name: "ops" }], new Map([["pay", [{ dir: "D:/x" }]]]), "")], [["pay", "Card payments"], ["ops", "No sessions yet"]], "a description first");
  eq([...folderLines([{ name: "pay", description: "Card payments", written: "Refunds and retries" }, { name: "ops", written: "Deploys" }], new Map([["ops", [{ dir: "D:/x" }]]]), "")], [["pay", "Card payments"], ["ops", "Deploys"]], "then the written one, before where its sessions are");
});

test("folder_lines_of_a_long_list_are_one_pass", () => {
  let reads = 0;
  const place = (i: number): Place => ({
    get dir() {
      reads++;
      return `C:/Users/me/code/f${i % 200}/s${i}`;
    },
  });
  const F = Array.from({ length: 200 }, (_, i) => ({ name: `f${i}` }));
  const rows = new Map(F.map((f, i) => [f.name, Array.from({ length: 5 }, (_, k) => place(i + 200 * k))]));
  const lines = folderLines(F, rows, "C:/Users/me");
  eq([lines.get("f0"), lines.get("f199"), reads], ["~/code/f0", "~/code/f199", 1000], "200 folders, 1000 sessions: each read once");
});

test("Rail: the filter matches and the j / k walk", () => {
  eq([matches("", "a"), matches("API", "fix", "api-svc"), matches("zz", "a", undefined)], [true, true, false], "matches");
  eq([step(["a", "b", "c"], "a", 1), step(["a", "b", "c"], "c", 1), step(["a", "b"], "a", -1), step(["a", "b"], null, 1), step(["a", "b"], "x", -1), step([], "a", 1)], ["b", "c", "a", "a", "b", null], "step");
});

test("Rail: the folders the filter keeps", () => {
  const F = [{ name: "pay" }, { name: "infra" }, { name: "empty" }];
  const S = [{ name: "api" }, { name: "lost" }, { name: "tf" }];
  const of = (s: string) => (s === "tf" ? "infra" : "pay");
  const kept = (q: string) => keep(F, S, q, of).map((f) => f.name);
  eq(["", "tf", "lost", "emp", "zz"].map(kept), [["pay", "infra", "empty"], ["infra"], ["pay"], ["empty"], []], "keep: a folder's name, or one of its sessions'");
});

test("Rail: where a folder drag lands", () => {
  const row = (name: string, i: number, rank: number): Spot => ({ name, y: i * 20, h: 20, rank });
  const spots = [row("pay", 0, 3), row("infra", 1, 3), row("empty", 2, 3)];
  const to = (y: number, name: string) => {
    const d = dropFolder(spots, y, name);
    return d && [d.before, d.over, d.below, d.pinned];
  };
  eq([to(45, "pay"), to(55, "pay"), to(5, "empty"), to(25, "empty")], [["empty", "empty", false, undefined], [null, "empty", true, undefined], ["pay", "pay", false, undefined], ["infra", "infra", false, undefined]], "in one group: above a row, or under the last one");
  eq([to(5, "pay"), to(500, "pay"), to(5, "gone")], [undefined, undefined, undefined], "on itself, past the rows, or a row that is not drawn");
});

test("Rail: a drag between Pinned and Others pins and unpins; a place stays among its own", () => {
  const spots = ([["a", 0], ["b", 0], ["Web", 1], ["Docs", 2], ["c", 3], ["d", 3]] as const).map(([name, rank], i) => ({ name, y: i * 20, h: 20, rank }));
  const to = (y: number, name: string) => {
    const d = dropFolder(spots, y, name);
    return d && [d.before, d.pinned];
  };
  eq([to(5, "d"), to(35, "d")], [["a", true], [null, true]], "into Pinned: above its first row, under its last");
  eq([to(85, "a"), to(115, "a")], [["c", false], [null, false]], "out of it");
  for (const [y, name] of [[45, "c"], [65, "a"], [5, "Web"], [85, "Docs"], [65, "Web"], [45, "Docs"]] as const) eq(to(y, name), undefined, `${name} at ${y} lands nowhere`);
});

test("Rail: one ticker for the rail's and the strip's marks, stopped while the window is hidden", () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    // node's mock runs a timer armed inside a tick only at a later tick: advance in the ticker's own steps.
    const pass = (ms: number) => {
      for (let t = 0; t < ms; t += 100) mock.timers.tick(100);
    };
    let steps = 0;
    const follow = ticker(() => steps++);
    follow("rail", true, true);
    follow("strip", true, true);
    pass(300);
    eq(steps, 3, "two callers working: one timer, a step every 100 ms");
    follow("rail", false, true);
    pass(100);
    eq(steps, 4, "one still working: it keeps stepping");
    follow("strip", true, false);
    pass(1000);
    eq(steps, 4, "the window hidden (or motion off): no step, no timer");
    follow("strip", true, true);
    pass(200);
    eq(steps, 6, "shown again: it resumes");
    follow("strip", false, true);
    pass(1000);
    eq(steps, 6, "none working: stopped");
  } finally {
    mock.timers.reset();
  }
});

test("sameDrop: a move over the same half of a row is no news", () => {
  const spots: Spot[] = [{ name: "a", y: 0, h: 28, rank: 3 }, { name: "b", y: 28, h: 28, rank: 3 }, { name: "c", y: 56, h: 28, rank: 0 }];
  const at = (y: number) => dropFolder(spots, y, "a");
  eq([sameDrop(at(30), at(38)), sameDrop(at(30), at(50)), sameDrop(at(50), at(58)), sameDrop(at(30), at(5)), sameDrop(at(5), undefined)], [true, false, false, false, true], "the same half, its other half, another row, itself, nowhere twice");
});

test("a place is never the folder of a session: the filter and the lines", () => {
  const folders = [{ name: "Web", view: "web:page" }, { name: "work" }];
  eq(keep(folders, [{ name: "lost" }], "we", () => "work").map((f) => f.name), ["Web"], "a place is found by its name");
  eq([...folderLines([...folders, { name: "Docs", view: "web:page", description: "Our docs" }], new Map(), "")], [["Web", "extension"], ["work", "No sessions yet"], ["Docs", "Our docs"]], "what a place's line says");
});
