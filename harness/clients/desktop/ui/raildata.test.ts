// The rail's data with no drawing, under node: `node --test harness/clients/desktop/ui/raildata.test.ts` (node
// 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { mock, test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { dropFolder, folderLines, keep, matches, short, step, ticker, type Place, type Row, type Spot } from "./raildata.ts";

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
  const S: Row[] = [{ name: "api", folder: "pay" }, { name: "lost", folder: "gone" }, { name: "tf", folder: "infra" }];
  eq([keep(F, S, ""), keep(F, S, "tf"), keep(F, S, "lost"), keep(F, S, "emp"), keep(F, S, "zz")], [["pay", "infra", "empty"], ["infra"], ["pay"], ["empty"], []], "keep: a session's name, a gone folder's session in the first");
});

test("Rail: where a folder drag lands", () => {
  const spots: Spot[] = [{ name: "pay", y: 0, h: 20 }, { name: "infra", y: 20, h: 20 }, { name: "empty", y: 40, h: 20 }];
  eq([dropFolder(spots, 45, "pay"), dropFolder(spots, 55, "pay"), dropFolder(spots, 5, "empty"), dropFolder(spots, 5, "pay"), dropFolder(spots, 500, "pay"), dropFolder(spots, 25, "empty")], ["empty", null, "pay", undefined, undefined, "infra"], "dropFolder");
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

test("a place is never the folder of a session: the filter and the lines", () => {
  const folders = [{ name: "Web", view: "web:page" }, { name: "work" }];
  eq(keep(folders, [{ name: "lost" }, { name: "odd", folder: "Web" }], "lost"), ["work"], "a session with no folder counts in the first one of sessions");
  eq(keep(folders, [{ name: "odd", folder: "Web" }], "we"), ["Web"], "a place is found by its name");
  eq([...folderLines([...folders, { name: "Docs", view: "web:page", description: "Our docs" }], new Map(), "")], [["Web", "extension"], ["work", "No sessions yet"], ["Docs", "Our docs"]], "what a place's line says");
});
