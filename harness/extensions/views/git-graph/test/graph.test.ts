import { execFileSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { FOLLOW_DELAY, follower, installBridge } from "@getorrery/app";
import { createDouble, execOk, refuse, type Double } from "@getorrery/app/testing";
import {
  BRANCH_ARGS,
  branchProblem,
  branchText,
  changeArgs,
  commitMenu,
  commitsAfter,
  dirtyCount,
  filterRows,
  loadDetail,
  loadFiles,
  loadGraph,
  loadSides,
  nextItem,
  LOG_ARGS,
  logArgs,
  parseBranches,
  parseDetail,
  parseLog,
  parseNameStatus,
  parseNumstat,
  parseRefs,
  resetSteps,
  resetText,
  rowText,
  runWrite,
  writeArgs,
  writeFailure,
} from "../views/graph";

const US = "\x1f";
const NUL = "\x00";
const z = (...parts: string[]) => parts.join(NUL) + NUL;
const BRANCHES = [`*${US}main${US}origin/main${US}[ahead 1]`, ` ${US}fix/x${US}${US}`, ` ${US}old${US}origin/old${US}[gone]`, ""].join("\n");
const LOG = [
  `*   ${US}a1b2c3d${US}HEAD -> main, origin/main${US}Merge fix/x${US}Ann${US}2 hours ago`,
  "|\\  ",
  `| * ${US}e4f5a6b${US}fix/x${US}Fix the thing${US}Bo${US}3 hours ago${US}e4f5a6b0000000000000000000000000000000ff`,
  "|/  ",
  `* ${US}c7d8e9f${US}${US}First${US}Ann${US}2 days ago`,
  "",
].join("\n");

describe("parse", () => {
  it("reads branches, the current one, upstreams and tracking", () => {
    expect(parseBranches(BRANCHES).map(branchText)).toEqual(["* main → origin/main (ahead 1)", "  fix/x", "  old → origin/old (gone)"]);
  });

  it("reads commits and the graph rows between them", () => {
    const rows = parseLog(LOG);
    expect(rows.map(rowText)).toEqual([
      "*   a1b2c3d (HEAD -> main, origin/main) Merge fix/x",
      "|\\",
      "| * e4f5a6b (fix/x) Fix the thing",
      "|/",
      "* c7d8e9f First",
    ]);
    expect(rows[2].commit).toEqual({ hash: "e4f5a6b", refs: "fix/x", subject: "Fix the thing", author: "Bo", age: "3 hours ago", full: "e4f5a6b0000000000000000000000000000000ff" });
  });

  it("reads nothing from empty output", () => {
    expect(parseLog("")).toEqual([]);
    expect(parseBranches("")).toEqual([]);
  });

  it("reads without optional locks, a page at a time", () => {
    expect(LOG_ARGS[0]).toBe("--no-optional-locks");
    expect(BRANCH_ARGS[0]).toBe("--no-optional-locks");
    expect(logArgs(400)).toContain("400");
  });
});

describe("filter", () => {
  const rows = parseLog(LOG);
  it("keeps the commits whose subject, author or hash prefix matches, in any case, and drops the lane rows", () => {
    expect(filterRows(rows, "THING").map((r) => r.commit?.hash)).toEqual(["e4f5a6b"]);
    expect(filterRows(rows, "ann").map((r) => r.commit?.hash)).toEqual(["a1b2c3d", "c7d8e9f"]);
    expect(filterRows(rows, "c7d").map((r) => r.commit?.hash)).toEqual(["c7d8e9f"]);
    expect(filterRows(rows, "e4f5a6b0000").map((r) => r.commit?.hash)).toEqual(["e4f5a6b"]);
    expect(filterRows(rows, "8e9")).toEqual([]); // a hash matches from its start only
  });
  it("keeps every row for a blank filter", () => {
    expect(filterRows(rows, "  ")).toBe(rows);
  });
});

describe("refs, details and files", () => {
  it("sorts the refs by kind, knowing a local branch with a slash from a remote one", () => {
    expect(parseRefs("HEAD -> main, origin/main, fix/x, tag: v1.0", new Set(["main", "fix/x"]))).toEqual([
      { name: "main", kind: "head" },
      { name: "origin/main", kind: "remote" },
      { name: "fix/x", kind: "local" },
      { name: "v1.0", kind: "tag" },
    ]);
    expect(parseRefs("", new Set())).toEqual([]);
  });

  it("reads a commit's details, a merge's two parents and a message with a body", () => {
    expect(parseDetail(`abc${US}p1 p2${US}Ann${US}ann@x.y${US}2026-12-06 10:00${US}Subject\r\n\r\nBody line\n\n`)).toEqual({
      hash: "abc",
      parents: ["p1", "p2"],
      author: "Ann",
      email: "ann@x.y",
      date: "2026-12-06 10:00",
      message: "Subject\n\nBody line",
    });
    expect(parseDetail(`abc${US}${US}A${US}${US}d${US}First\n`).parents).toEqual([]);
  });

  it("reads a commit's files, a rename by its new path and its old one", () => {
    expect(parseNameStatus(z("M", "src/a.ts", "A", "new.ts", "R100", "old.ts", "moved.ts"))).toEqual([
      { status: "M", path: "src/a.ts" },
      { status: "A", path: "new.ts" },
      { status: "R", from: "old.ts", path: "moved.ts" },
    ]);
  });

  it("reads the lines added and removed, a binary file as null, a rename by its new path", () => {
    const n = parseNumstat("\n" + z("2\t1\ta.txt", "-\t-\tbin.dat", "0\t0\t", "old.txt", "new.txt"));
    expect([...n]).toEqual([
      ["a.txt", { add: 2, del: 1 }],
      ["bin.dat", { add: null, del: null }],
      ["new.txt", { add: 0, del: 0 }],
    ]);
  });

  it("asks git show for one commit (against its first parent) and git diff for a range", () => {
    expect(changeArgs({ hash: "abc" }, "--numstat")).toEqual(["--no-optional-locks", "show", "--format=", "--no-color", "-M", "--diff-merges=first-parent", "--numstat", "-z", "abc"]);
    expect(changeArgs({ base: "a", tip: "b" }, "--name-status")).toEqual(["--no-optional-locks", "diff", "--no-color", "-M", "--name-status", "-z", "a", "b"]);
  });
});

describe("the commit menu's rules", () => {
  it("runs each command on the commit", () => {
    expect(writeArgs({ kind: "checkout" }, "abc")).toEqual(["checkout", "--detach", "abc"]);
    expect(writeArgs({ kind: "branch", name: "x" }, "abc")).toEqual(["branch", "x", "abc"]);
    expect(writeArgs({ kind: "cherry-pick" }, "abc")).toEqual(["cherry-pick", "abc"]);
    expect(writeArgs({ kind: "revert" }, "abc")).toEqual(["revert", "--no-edit", "abc"]);
    expect(writeArgs({ kind: "reset", mode: "hard" }, "abc")).toEqual(["reset", "--hard", "abc"]);
  });

  it("refuses a branch name git would refuse, or one taken", () => {
    expect(branchProblem("  ", [])).toBe("Name the branch.");
    expect(branchProblem("main", ["main"])).toBe("main exists already: pick another name.");
    for (const bad of ["a b", "-x", "x/", "a..b", "x.lock", "a~1", "a:b", "@"]) expect(branchProblem(bad, []), bad).toMatch(/branch name has no/);
    expect(branchProblem("feature/login", ["main"])).toBeUndefined();
  });

  it("takes a second confirmation only for a hard reset over uncommitted changes", () => {
    expect(resetSteps("hard", 2)).toBe(2);
    expect(resetSteps("hard", 0)).toBe(1);
    expect(resetSteps("mixed", 5)).toBe(1);
    expect(resetSteps("soft", 5)).toBe(1);
  });

  it("names what a reset loses", () => {
    expect(resetText("soft", "main", "abc1234", 2, 0)).toBe("main moves back to abc1234: the 2 commits after it leave the branch; their changes stay, staged.");
    expect(resetText("mixed", "main", "abc1234", 1, 3)).toBe("main moves back to abc1234: the commit after it leaves the branch; their changes stay in your files, unstaged.");
    expect(resetText("hard", "main", "abc1234", 2, 1)).toBe(
      "main moves back to abc1234: the 2 commits after it leave the branch. Lost from your files: the changes of the 2 commits after it and 1 uncommitted file change. Commits stay in git reflog for a while; uncommitted changes do not.",
    );
    expect(resetText("hard", "main", "abc1234", 0, 0)).toMatch(/^main stays at abc1234\. Lost from your files: nothing\./);
  });

  it("shows git's message with what to do", () => {
    expect(writeFailure("cherry-pick", "error: could not apply abc... x\nCONFLICT (content)", 1).fix).toBe("Resolve the conflicts in Changes and commit, or run git cherry-pick --abort in a terminal.");
    expect(writeFailure("checkout", "error: Your local changes to the following files would be overwritten by checkout", 1).fix).toMatch(/Commit or stash/);
    expect(writeFailure("branch", "fatal: a branch named 'x' already exists", 128)).toEqual({ why: "fatal: a branch named 'x' already exists", fix: "Pick another name." });
    expect(writeFailure("revert", "", 1)).toEqual({ why: "git exited with code 1.", fix: "Fix what git says, then try again." });
  });
});

describe("with the double", () => {
  it("reads a commit's files in the agent's folder", async () => {
    const span = { hash: "a1b2c3d" };
    const app = createDouble({
      answers: { [`exec git ${changeArgs(span, "--name-status").join(" ")}`]: execOk(z("D", "gone.ts")), [`exec git ${changeArgs(span, "--numstat").join(" ")}`]: execOk(z("0\t3\tgone.ts")) },
    }).install();
    expect(await loadFiles("/p", span)).toEqual({ ok: true, files: [{ status: "D", path: "gone.ts", add: 0, del: 3 }] });
    expect(app.calls[0].args[2]).toEqual({ cwd: "/p" });
    app.uninstall();
  });

  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const B = `exec git ${BRANCH_ARGS.join(" ")}`;
  const L = `exec git ${LOG_ARGS.join(" ")}`;

  it("runs both reads in the agent's folder", async () => {
    app = createDouble({ answers: { [B]: execOk(BRANCHES), [L]: execOk(LOG) } }).install();
    const g = await loadGraph("/p/shop");
    expect(g.ok && [g.branches.length, g.rows.length]).toEqual([3, 5]);
    expect(app.calls.map((c) => c.args[2])).toEqual([{ cwd: "/p/shop" }, { cwd: "/p/shop" }]);
  });

  it("says a folder is not a repository, and a repository without commits", async () => {
    app = createDouble({ answers: { [B]: execOk("", 128, "fatal: not a git repository (or any of the parent directories): .git") } }).install();
    expect(await loadGraph("/tmp")).toMatchObject({ ok: false, why: "This folder is not a git repository." });
    app.answers[B] = execOk("");
    app.answers[L] = execOk("", 128, "fatal: your current branch 'main' does not have any commits yet");
    expect(await loadGraph("/p")).toEqual({ ok: false, why: "No commits yet.", fix: "Make a first commit, then press r." });
  });

  it("shows the node's refusal as it is", async () => {
    app = createDouble({ answers: { [B]: refuse("`git-graph` may not run `git`", 'add "git" to [requires] spawn') } }).install();
    expect(await loadGraph("/p")).toMatchObject({ ok: false, why: "`git-graph` may not run `git`" });
  });
});

// A real repository in a temp folder, the bridge's `exec` running the real git: what the parsers meet in practice.
describe("on a real repository", () => {
  let dir = "";
  const git = (...args: string[]) => execFileSync("git", args, { cwd: dir, encoding: "utf8" }).trim();
  const hashes: string[] = [];
  beforeAll(() => {
    dir = mkdtempSync(join(tmpdir(), "git-graph-"));
    git("init", "-q", "-b", "main");
    git("config", "user.name", "Ann");
    git("config", "user.email", "ann@x.y");
    git("config", "core.autocrlf", "false");
    writeFileSync(join(dir, "a.txt"), "one\ntwo\n");
    writeFileSync(join(dir, "old.txt"), "keep me\n");
    git("add", ".");
    git("commit", "-q", "-m", "First");
    hashes.push(git("rev-parse", "HEAD"));
    writeFileSync(join(dir, "a.txt"), "one\nTWO\nthree\n");
    git("mv", "old.txt", "new.txt");
    writeFileSync(join(dir, "bin.dat"), Buffer.from([0, 1, 2]));
    git("add", ".");
    git("commit", "-q", "-m", "Second", "-m", "With a body.");
    hashes.push(git("rev-parse", "HEAD"));
    writeFileSync(join(dir, "c.txt"), "c\n");
    git("add", ".");
    git("commit", "-q", "-m", "Third");
    hashes.push(git("rev-parse", "HEAD"));
    const d = createDouble();
    installBridge({
      ...d.bridge,
      async exec(cmd: string, args: string[], opts: { cwd?: string }) {
        try {
          const stdout = execFileSync(cmd, args, { cwd: opts.cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
          return { ok: true, value: { code: 0, stdout, stderr: "", truncated: false } };
        } catch (e: any) {
          return { ok: true, value: { code: e.status ?? 1, stdout: String(e.stdout ?? ""), stderr: String(e.stderr ?? ""), truncated: false } };
        }
      },
    } as any);
  });
  afterAll(() => {
    installBridge(undefined);
    rmSync(dir, { recursive: true, force: true });
  });

  it("reads the history with full hashes", async () => {
    const g = await loadGraph(dir);
    expect(g.ok && g.rows.map((r) => r.commit?.full)).toEqual([...hashes].reverse());
  });

  it("reads a commit's details", async () => {
    const d = await loadDetail(dir, hashes[1]);
    expect(d.ok && d.detail).toMatchObject({ hash: hashes[1], parents: [hashes[0]], author: "Ann", email: "ann@x.y", message: "Second\n\nWith a body." });
  });

  it("reads a commit's files with their counts, a rename and a binary file", async () => {
    const f = await loadFiles(dir, { hash: hashes[1] });
    expect(f.ok && f.files).toEqual([
      { status: "M", path: "a.txt", add: 2, del: 1 },
      { status: "A", path: "bin.dat", add: null, del: null },
      { status: "R", from: "old.txt", path: "new.txt", add: 0, del: 0 },
    ]);
    const root = await loadFiles(dir, { hash: hashes[0] });
    expect(root.ok && root.files.map((x) => x.status + x.path)).toEqual(["Aa.txt", "Aold.txt"]);
  });

  it("reads a range's files and a file's two sides", async () => {
    const span = { base: hashes[0], tip: hashes[2] };
    const f = await loadFiles(dir, span);
    expect(f.ok && f.files.map((x) => x.status + x.path)).toEqual(["Ma.txt", "Abin.dat", "Ac.txt", "Rnew.txt"]);
    const a = f.ok ? f.files[0] : undefined;
    expect(await loadSides(dir, span, a!)).toEqual({ ok: true, old: "one\ntwo\n", new: "one\nTWO\nthree\n" });
    expect(await loadSides(dir, { hash: hashes[0] }, { status: "A", path: "a.txt" })).toEqual({ ok: true, old: "", new: "one\ntwo\n" });
    expect(await loadSides(dir, { hash: hashes[1] }, { status: "A", path: "bin.dat", add: null, del: null })).toMatchObject({ ok: false, why: "This is a binary file." });
  });

  it("counts what a reset loses, and creates a branch; a taken name fails with git's message", async () => {
    expect(await commitsAfter(dir, hashes[0])).toBe(2);
    writeFileSync(join(dir, "a.txt"), "dirty\n");
    expect(await dirtyCount(dir)).toBe(1);
    git("checkout", "--", "a.txt");
    expect(await runWrite(dir, { kind: "branch", name: "here" }, hashes[0])).toEqual({ ok: true });
    expect(git("rev-parse", "here")).toBe(hashes[0]);
    expect(await runWrite(dir, { kind: "branch", name: "here" }, hashes[0])).toMatchObject({ ok: false, fix: "Pick another name." });
  });

  it("resets, and reverts with a new commit", async () => {
    expect(await runWrite(dir, { kind: "revert" }, hashes[2])).toEqual({ ok: true });
    expect(git("log", "-1", "--format=%s")).toBe('Revert "Third"');
    expect(await runWrite(dir, { kind: "reset", mode: "hard" }, hashes[2])).toEqual({ ok: true });
    expect(git("rev-parse", "HEAD")).toBe(hashes[2]);
  });
});


describe("following the folder (audit P2)", () => {
  afterEach(() => vi.useRealTimers());

  it("runs git log once for a burst of folder changes, and drops an answer for a folder left", async () => {
    vi.useFakeTimers();
    let dir: string | undefined = "C:/a";
    const pending: Array<() => void> = [];
    const read = vi.fn((d: string) => new Promise<string>((r) => pending.push(() => r(d))));
    const apply = vi.fn();
    const f = follower(() => dir, read, apply);
    for (const d of ["C:/b", "C:/c"]) {
      f.changed();
      dir = d;
    }
    f.changed();
    await vi.advanceTimersByTimeAsync(FOLLOW_DELAY - 1);
    expect(read).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(read.mock.calls).toEqual([["C:/c"]]);
    dir = "C:/d";
    pending[0]();
    await vi.advanceTimersByTimeAsync(0);
    expect(apply).not.toHaveBeenCalled();
    void f.now();
    pending[1]();
    await vi.advanceTimersByTimeAsync(0);
    expect(apply).toHaveBeenCalledWith("C:/d", "C:/d");
    // Gone: a change pending is never read.
    f.changed();
    f.stop();
    await vi.advanceTimersByTimeAsync(FOLLOW_DELAY);
    expect(read).toHaveBeenCalledTimes(2);
  });
});

describe("the commit menu by key (audit B11)", () => {
  it("lists the commands, compare needing another commit selected, writes off while one runs", () => {
    const items = commitMenu("abc1234", "abc1234", false);
    const ids = items.map((it) => (it === "rule" ? "—" : it.id));
    expect(ids).toEqual(["copy-hash", "copy-message", "—", "compare", "—", "branch", "checkout", "cherry-pick", "revert", "—", "reset"]);
    expect(items.find((it) => it !== "rule" && it.id === "compare")).toMatchObject({ disabled: true });
    expect(commitMenu("abc1234", "def5678", false).find((it) => it !== "rule" && it.id === "compare")).toMatchObject({ text: "Compare with def5678", disabled: false });
    expect(commitMenu("abc1234", undefined, true).filter((it) => it !== "rule" && it.disabled).map((it) => it !== "rule" && it.id)).toEqual(["compare", "branch", "checkout", "cherry-pick", "revert", "reset"]);
  });

  it("walks the arrows past rules and disabled items, and stays at either end", () => {
    const items = commitMenu("abc1234", "abc1234", false);
    expect(nextItem(items, -1, 1)).toBe(0);
    expect(nextItem(items, 1, 1)).toBe(5); // past the rule and the disabled compare
    expect(nextItem(items, 5, -1)).toBe(1);
    expect(nextItem(items, 10, 1)).toBe(10);
    expect(nextItem(items, 0, -1)).toBe(0);
  });
});
