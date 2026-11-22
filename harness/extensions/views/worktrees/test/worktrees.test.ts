import { afterEach, describe, expect, it } from "vitest";
import { createDouble, execOk, fail, refuse, type Double } from "@getorrery/app/testing";
import { branchProblem, createWorktree, LIST_ARGS, loadWorktrees, newAgentIn, newPath, parseWorktrees, worktreeText } from "../views/worktrees";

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

describe("parse", () => {
  it("reads each worktree, its branch and its state in words", () => {
    expect(parseWorktrees(PORCELAIN).map(worktreeText)).toEqual(["main · a1b2c3d", "fix/x · e4f5a6b · locked", "detached at c7d8e9f · ✗ folder gone"]);
    expect(parseWorktrees(PORCELAIN.replace(/\n/g, "\r\n"))[0].path).toBe("C:/p/shop");
    expect(parseWorktrees("")).toEqual([]);
  });

  it("puts a new worktree beside the main one, named after both", () => {
    expect(newPath("C:/p/shop", "fix/login")).toBe("C:/p/shop-fix-login");
    expect(newPath("C:\\p\\shop", "a b")).toBe("C:\\p\\shop-a-b");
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
  const ADD = "exec git worktree add -b fix/login -- C:/p/shop-fix-login";

  it("lists in the agent's folder", async () => {
    app = createDouble({ answers: { [LIST]: execOk(PORCELAIN) } }).install();
    const l = await loadWorktrees("C:/p/shop");
    expect(l.ok && l.worktrees.length).toBe(3);
    expect(app.calls[0].args[2]).toEqual({ cwd: "C:/p/shop" });
  });

  it("makes the worktree, then opens New agent in it with agent.new", async () => {
    app = createDouble({ answers: { [ADD]: execOk("") } }).install();
    expect(await createWorktree("C:/p/shop", "C:/p/shop", "fix/login")).toEqual({ ok: true, path: "C:/p/shop-fix-login" });
    expect(app.calls.map((c) => [c.fn, ...c.args.slice(0, 2)])).toEqual([
      ["exec", "git", ["worktree", "add", "-b", "fix/login", "--", "C:/p/shop-fix-login"]],
      ["run", "agent.new", ["C:/p/shop-fix-login"]],
    ]);
  });

  it("refuses a bad name without running git, and says a taken branch with the fix", async () => {
    app = createDouble({ answers: { [ADD]: execOk("", 255, "fatal: a branch named 'fix/login' already exists") } }).install();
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
