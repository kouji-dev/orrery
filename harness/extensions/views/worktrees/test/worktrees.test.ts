import { afterEach, describe, expect, it, vi } from "vitest";
import { FOLLOW_DELAY, follower } from "@getorrery/app";
import { createDouble, execOk, fail, refuse, type Double } from "@getorrery/app/testing";
import {
  BRANCHES_ARGS,
  branchProblem,
  createWorktree,
  focusAgent,
  mapLimit,
  STATUS_AT_ONCE,
  LIST_ARGS,
  loadBranches,
  loadStatus,
  pruneWorktrees,
  setLocked,
  loadWorktrees,
  newAgentIn,
  parseStatus,
  parseWorktrees,
  removeWorktree,
  samePath,
  STATUS_ARGS,
  worktreeText,
} from "../views/worktrees";

const PORCELAIN = [
  "worktree C:/p/shop",
  "HEAD a1b2c3d4e5f60718293a4b5c6d7e8f9012345678",
  "branch refs/heads/main",
  "",
  "worktree C:/p/shop-fix-x",
  "HEAD e4f5a6b7c8d90718293a4b5c6d7e8f9012345678",
  "branch refs/heads/fix/x",
  "locked reason here",
  "",
  "worktree C:/p/gone",
  "HEAD c7d8e9f00000000000000000000000000000000",
  "detached",
  "prunable gitdir file points to non-existent location",
  "",
].join("\n");
/** Where New session makes the worktree (the host's `worktreePath`). */
const WHERE = { "worktreePath C:/p/shop fix/login": "C:/p/shop-worktrees/fix-login" };

describe("parse", () => {
  it("reads each worktree, its branch and its state in words", () => {
    expect(parseWorktrees(PORCELAIN).map(worktreeText)).toEqual(["main · a1b2c3d", "fix/x · e4f5a6b · locked", "detached at c7d8e9f · ✗ folder gone"]);
    expect(parseWorktrees(PORCELAIN.replace(/\n/g, "\r\n"))[0].path).toBe("C:/p/shop");
    expect(parseWorktrees("")).toEqual([]);
  });

  it("says what is wrong with a branch name before git runs", () => {
    expect(branchProblem("fix/login")).toBeUndefined();
    expect(branchProblem("")).toBeDefined();
    expect(branchProblem("a b")).toBeDefined();
    expect(branchProblem("-x")).toBeDefined();
    expect(branchProblem("a..b")).toBeDefined();
    expect(branchProblem("x.lock")).toBeDefined();
  });
});

describe("with the double", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const LIST = `exec git ${LIST_ARGS.join(" ")}`;
  const ADD = "exec git worktree add -b fix/login -- C:/p/shop-worktrees/fix-login";

  it("lists in the agent's folder", async () => {
    app = createDouble({ answers: { [LIST]: execOk(PORCELAIN) } }).install();
    const l = await loadWorktrees("C:/p/shop");
    expect(l.ok && l.worktrees.length).toBe(3);
    expect(app.calls[0].args[2]).toEqual({ cwd: "C:/p/shop" });
  });

  it("makes the worktree, then opens New agent in it with agent.new", async () => {
    app = createDouble({ answers: { ...WHERE, [ADD]: execOk("") } }).install();
    expect(await createWorktree("C:/p/shop", "C:/p/shop", "fix/login")).toEqual({ ok: true, path: "C:/p/shop-worktrees/fix-login" });
    expect(app.calls.map((c) => [c.fn, ...c.args.slice(0, 2)])).toEqual([
      ["worktreePath", "C:/p/shop", "fix/login"],
      ["exec", "git", ["worktree", "add", "-b", "fix/login", "--", "C:/p/shop-worktrees/fix-login"]],
      ["run", "agent.new", ["C:/p/shop-worktrees/fix-login"]],
    ]);
  });

  it("makes it where New session does, and says so when the app has no folder for it", async () => {
    app = createDouble({ answers: { "worktreePath C:/p/shop fix/login": "D:/wt/fix-login", "exec git worktree add -b fix/login -- D:/wt/fix-login": execOk("") } }).install();
    expect(await createWorktree("C:/p/shop", "C:/p/shop", "fix/login")).toEqual({ ok: true, path: "D:/wt/fix-login" });
    app.answers["worktreePath C:/p/shop fix/login"] = fail("`worktreePath` is not an @getorrery/app call");
    expect(await createWorktree("C:/p/shop", "C:/p/shop", "fix/login")).toMatchObject({ ok: false, fix: "Update Orrery, then try again." });
    expect(app.calls.filter((c) => c.fn === "exec").length).toBe(1);
  });

  it("refuses a bad name without running git, and says a taken branch with the fix", async () => {
    app = createDouble({ answers: { ...WHERE, [ADD]: execOk("", 255, "fatal: a branch named 'fix/login' already exists") } }).install();
    expect(await createWorktree("C:/p/shop", "C:/p/shop", "a b")).toMatchObject({ ok: false, why: "A branch name has no spaces." });
    expect(app.calls).toEqual([]);
    expect(await createWorktree("C:/p/shop", "C:/p/shop", "fix/login")).toEqual({
      ok: false,
      why: "a branch named 'fix/login' already exists",
      fix: "Pick another branch name (n).",
    });
  });

  it("says how to start the agent by hand when agent.new fails, and shows a refusal", async () => {
    app = createDouble({ answers: { "run agent.new": fail("no such command") } }).install();
    expect(await newAgentIn("C:/p/x")).toMatchObject({ ok: false, fix: expect.stringContaining("C:/p/x") });
    app.answers[LIST] = refuse("`worktrees` may not run `git`", 'add "git" to [requires] spawn');
    expect(await loadWorktrees("C:/p")).toMatchObject({ ok: false, why: "`worktrees` may not run `git`" });
  });
});

describe("each worktree's state, and deleting one", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());

  it("reads ahead, behind and the changed files from git status", () => {
    const out = ["# branch.oid abc", "# branch.head fix/x", "# branch.upstream origin/fix/x", "# branch.ab +2 -1", "1 .M N... 100644 100644 100644 a b src/a.ts", "? new.txt", ""].join("\r\n");
    expect(parseStatus(out)).toEqual({ ahead: 2, behind: 1, changed: 2 });
    expect(parseStatus("# branch.head main\n")).toEqual({ changed: 0 });
  });

  it("reads a worktree's state in its own folder, and nothing when git cannot", async () => {
    app = createDouble({ answers: { [`exec git ${STATUS_ARGS.join(" ")}`]: execOk("# branch.ab +0 -3\n") } }).install();
    expect(await loadStatus("C:/p/shop-fix-x")).toEqual({ ahead: 0, behind: 3, changed: 0 });
    expect(app.calls[0].args[2]).toEqual({ cwd: "C:/p/shop-fix-x" });
    app.answers[`exec git ${STATUS_ARGS.join(" ")}`] = execOk("", 128, "fatal: cannot change to 'C:/gone'");
    expect(await loadStatus("C:/gone")).toBeUndefined();
  });

  it("knows a folder whatever its slashes or case", () => {
    expect(samePath("C:\\p\\Shop\\", "c:/p/shop")).toBe(true);
    expect(samePath("C:/p/shop", "C:/p/shop-x")).toBe(false);
  });

  it("deletes with git, never forced, and says what to do when git refuses", async () => {
    const RM = "exec git worktree remove -- C:/p/shop-fix-x";
    app = createDouble({ answers: { [RM]: execOk("") } }).install();
    expect(await removeWorktree("C:/p/shop", "C:/p/shop-fix-x")).toEqual({ ok: true });
    app.answers[RM] = execOk("", 128, "fatal: 'C:/p/shop-fix-x' contains modified or untracked files, use --force to delete it");
    expect(await removeWorktree("C:/p/shop", "C:/p/shop-fix-x")).toMatchObject({ ok: false, fix: expect.stringContaining("Commit or discard") });
  });
});

describe("following the folder (audit P2)", () => {
  afterEach(() => vi.useRealTimers());

  it("reads a burst of folder changes once, and drops an answer for a folder left", async () => {
    vi.useFakeTimers();
    let dir: string | undefined = "C:/a";
    const pending: Array<(v: string) => void> = [];
    const read = vi.fn((d: string) => new Promise<string>((r) => pending.push(() => r(d))));
    const apply = vi.fn();
    const f = follower(() => dir, read, apply);
    f.changed();
    dir = "C:/b";
    f.changed();
    dir = "C:/c";
    f.changed();
    await vi.advanceTimersByTimeAsync(FOLLOW_DELAY);
    expect(read.mock.calls).toEqual([["C:/c"]]);
    // The folder changes while git reads: the late answer is not drawn.
    dir = "C:/d";
    pending[0]("");
    await vi.advanceTimersByTimeAsync(0);
    expect(apply).not.toHaveBeenCalled();
    // r reads at once, and its answer is drawn.
    void f.now();
    pending[1]("");
    await vi.advanceTimersByTimeAsync(0);
    expect(apply).toHaveBeenCalledWith("C:/d", "C:/d");
  });

  it("reads at most four worktrees' state at once, answers in order", async () => {
    let running = 0;
    let most = 0;
    const out = await mapLimit([1, 2, 3, 4, 5, 6, 7, 8, 9], STATUS_AT_ONCE, async (n) => {
      most = Math.max(most, ++running);
      await new Promise((r) => setTimeout(r, 1));
      running--;
      return n * 2;
    });
    expect(most).toBe(4);
    expect(out).toEqual([2, 4, 6, 8, 10, 12, 14, 16, 18]);
    expect(await mapLimit([], 4, async () => 1)).toEqual([]);
  });
});

describe("a base, lock and prune", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());

  it("reads git without taking its lock", () => {
    for (const args of [LIST_ARGS, STATUS_ARGS, BRANCHES_ARGS]) expect(args[0]).toBe("--no-optional-locks");
  });

  it("starts the new branch from the base picked", async () => {
    const ADD = "exec git worktree add -b fix/login -- C:/p/shop-worktrees/fix-login develop";
    app = createDouble({ answers: { ...WHERE, [ADD]: execOk("") } }).install();
    expect(await createWorktree("C:/p/shop", "C:/p/shop", "fix/login", "develop")).toEqual({ ok: true, path: "C:/p/shop-worktrees/fix-login" });
  });

  it("lists the local branches, and none when git cannot", async () => {
    const KEY = `exec git ${BRANCHES_ARGS.join(" ")}`;
    app = createDouble({ answers: { [KEY]: execOk("main\r\nfix/x\n\n") } }).install();
    expect(await loadBranches("C:/p")).toEqual(["main", "fix/x"]);
    app.answers[KEY] = execOk("", 128, "fatal: not a git repository");
    expect(await loadBranches("C:/p")).toEqual([]);
  });

  it("locks, unlocks and prunes with git, and says what git refused", async () => {
    app = createDouble({
      answers: {
        "exec git worktree lock -- C:/p/x": execOk(""),
        "exec git worktree unlock -- C:/p/x": execOk("", 128, "fatal: 'C:/p/x' is not locked"),
        "exec git worktree prune": execOk(""),
      },
    }).install();
    expect(await setLocked("C:/p", "C:/p/x", true)).toEqual({ ok: true });
    expect(await setLocked("C:/p", "C:/p/x", false)).toMatchObject({ ok: false, why: "fatal: 'C:/p/x' is not locked" });
    expect(await pruneWorktrees("C:/p")).toEqual({ ok: true });
  });
});

describe("Enter goes to the agent (audit B20)", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const desk = {
    folders: [],
    tabs: [{ id: "t1", title: "fix", layout: "one" as const, panes: ["p1"], active: false }],
    panes: [{ id: "p1", tab: "t1", kind: "terminal", title: "fix-login", session: "fix-login", items: [], focused: false }],
    sessions: [],
  };

  it("puts the agent's terminal pane in front", async () => {
    app = createDouble({ state: { desk } }).install();
    expect(await focusAgent({ name: "fix-login" })).toEqual({ ok: true });
    expect(app.calls.find((c) => c.fn === "tabsAsk")?.args).toEqual(["focusPane", { pane: "p1" }]);
  });

  it("says what to do when the agent has no pane open", async () => {
    app = createDouble({ state: { desk } }).install();
    expect(await focusAgent({ name: "other" })).toEqual({ ok: false, why: "other has no pane open.", fix: "Open its session from the sidebar." });
  });
});
