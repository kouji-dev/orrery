// The actions an agent runs with `orrery command run changes.<id>`: each one against the test double (git answers
// from a table, nothing runs), as the app calls it, with the asking session's id. One refusal per kind of mistake,
// and the manifest's `[action.<id>]` tables equal the descriptors in code.
import { readFileSync } from "node:fs";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createDouble, execOk, fail, type Double } from "@getorrery/app/testing";
import type { Agent } from "@getorrery/app";
import { registerActions } from "../views/actions";
import { SPECS, toToml } from "../views/actions-spec";

vi.mock("@getorrery/app/ui", () => ({ cleanup: () => {} }));

const G = (args: string) => `exec git --no-optional-locks ${args}`;
const agent = (id: string, cwd: string, machine = "local"): Agent => ({ id, name: id, command: "claude", args: [], cwd, machine, state: "running" });
const repo = (over: Record<string, unknown> = {}) => ({
  [G("status --porcelain=v1 -z --untracked-files=all")]: execOk(" M a.ts\0?? n.ts\0A  s.ts\0"),
  [G("diff --numstat -z")]: execOk("1\t0\ta.ts\0"),
  [G("diff --cached --numstat -z")]: execOk("2\t0\ts.ts\0"),
  [G("symbolic-ref --short -q HEAD")]: execOk("main\n"),
  [G("for-each-ref --format=%(upstream:short)%00%(upstream:track,nobracket) refs/heads/main")]: execOk("origin/main\0ahead 1\n"),
  [G("rev-parse --revs-only --symbolic MERGE_HEAD REBASE_HEAD CHERRY_PICK_HEAD")]: execOk(""),
  [G("rev-parse --show-prefix")]: execOk("\n"),
  "list /agent/a.ts": fail("not a directory"),
  "list /agent/n.ts": fail("not a directory"),
  ...over,
});
const BRANCHES = G("for-each-ref --format=%(refname)%00%(HEAD)%00%(upstream:short) refs/heads refs/remotes");
const STASHES = G("stash list --format=%gd%x00%s");

describe("Changes actions", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  // The asking terminal is t-02 in /agent; the focused one is t-01 in /focus.
  const start = (answers: Record<string, unknown>) => {
    app = createDouble({ answers, state: { agents: [agent("t-01", "/focus"), agent("t-02", "/agent")], focused: agent("t-01", "/focus") } }).install();
    registerActions();
    return app;
  };
  const ask = (id: string, input: Record<string, unknown> = {}, session = "t-02") =>
    app!.runAction(`changes.${id}`, input, { kind: "agent", ...(session ? { session } : {}) });
  const host = () => app!.calls.filter((c) => c.fn === "run").map((c) => [c.args[0], ...(c.args[1] as string[])].join(" "));
  const ran = (what: string) => app!.calls.filter((c) => c.fn === "exec" && [c.args[0], ...(c.args[1] as string[])].join(" ").includes(what));

  it("status: branch, how far it is from its upstream, and both file lists, read in the asking session's folder", async () => {
    start(repo());
    const r = await ask("status");
    expect(r).toMatchObject({ ok: true, value: { branch: "main", upstream: "origin/main", ahead: 1, behind: 0, pending: "", detached: false } });
    const v = (r as { value: { staged: { path: string }[]; unstaged: { path: string }[] } }).value;
    expect(v.staged.map((f) => f.path)).toEqual(["s.ts"]);
    expect(v.unstaged.map((f) => f.path)).toEqual(["a.ts", "n.ts"]);
    expect(app!.calls.find((c) => c.fn === "exec")!.args[2]).toEqual({ cwd: "/agent" });
  });

  it("without a session it acts on the focused one", async () => {
    start(repo());
    await ask("status", {}, ""); // "": no session (undefined would take the default)
    expect(app!.calls.find((c) => c.fn === "exec")!.args[2]).toEqual({ cwd: "/focus" });
  });

  it("diff: a file's unified diff, the unstaged change first", async () => {
    start(repo({ [G("--literal-pathspecs diff --no-color --no-ext-diff -M -- a.ts")]: execOk("diff --git a/a.ts b/a.ts\n--- a/a.ts\n+++ b/a.ts\n@@ -1 +1,2 @@\n x\n+y\n") }));
    const r = await ask("diff", { path: "a.ts" });
    expect(r).toMatchObject({ ok: true, value: { path: "a.ts", staged: false, hunks: 1, binary: false, truncated: false } });
    expect((r as { value: { diff: string } }).value.diff).toContain("+y");
  });

  it("stage, unstage and stage-all run git add and reset, and say how many", async () => {
    start(repo({ "exec git --literal-pathspecs add -- a.ts n.ts": execOk(""), "exec git --literal-pathspecs reset -q -- s.ts": execOk(""), "exec git add --all": execOk("") }));
    expect(await ask("stage", { files: ["a.ts", "n.ts"] })).toEqual({ ok: true, value: { count: 2 } });
    expect(await ask("unstage", { files: ["s.ts"] })).toEqual({ ok: true, value: { count: 1 } });
    expect(await ask("stage-all")).toEqual({ ok: true, value: { count: 2 } });
  });

  describe("discard", () => {
    const RESTORE = "exec git --literal-pathspecs restore --worktree --";
    const TWO = { [G("status --porcelain=v1 -z --untracked-files=all")]: execOk(" M a.ts\0 M b.ts\0"), "list /agent/b.ts": fail("not a directory") };

    it("sends each file to the trash, once even when named twice", async () => {
      start(repo({ [`${RESTORE} a.ts`]: execOk("") }));
      expect(await ask("discard", { files: ["a.ts", "n.ts", "a.ts"] })).toEqual({ ok: true, value: { count: 2 } });
      expect(host()).toEqual(["fs.trash /agent/a.ts", "fs.trash /agent/n.ts"]);
      expect(ran("restore")).toHaveLength(1);
    });

    it("with no trash it changes nothing and says why", async () => {
      start(repo({ "run fs.trash": fail("could not move a.ts to the trash: in use; delete it permanently instead") }));
      const r = await ask("discard", { files: ["a.ts", "n.ts"] });
      expect(r).toMatchObject({ ok: false, error: expect.stringMatching(/^Nothing was discarded\. The trash did not take a\.ts\. .*focus this session/) });
      expect(r).not.toMatchObject({ error: expect.stringContaining("permanently") });
      expect(host()).toEqual(["fs.trash /agent/a.ts"]);
      expect(ran("restore")).toHaveLength(0);
    });

    it("stops at the first that fails and names what was done", async () => {
      start(repo({ ...TWO, [`${RESTORE} a.ts`]: execOk(""), [`${RESTORE} b.ts`]: execOk("", 128, "fatal: Unable to create 'index.lock': File exists.") }));
      expect(await ask("discard", { files: ["a.ts", "b.ts"] })).toMatchObject({
        ok: false,
        error: expect.stringMatching(/^Discarded a\.ts, then stopped\. b\.ts is in the Recycle Bin or Trash, but git could not finish: /),
      });
    });

    it("starts no file after 20 s, before the app gives up on the call, and says what was done", async () => {
      start(repo({ ...TWO, [`${RESTORE} a.ts`]: execOk("") }));
      const clock = vi.spyOn(Date, "now").mockImplementation(() => host().length * 21_000);
      const r = await ask("discard", { files: ["a.ts", "b.ts"] });
      clock.mockRestore();
      expect(r).toMatchObject({ ok: false, error: expect.stringMatching(/^Discarded a\.ts, then stopped\. 20 s passed/) });
      expect(host()).toEqual(["fs.trash /agent/a.ts"]);
    });

    it("a folder in the list refuses before the first runs", async () => {
      start(repo({ ...TWO, "list /agent/b.ts": [] }));
      expect(await ask("discard", { files: ["a.ts", "b.ts"] })).toMatchObject({ ok: false, error: expect.stringContaining("b.ts is a folder on disk.") });
      expect(host()).toEqual([]);
    });
  });

  it("commit: the staged files with the message", async () => {
    start(repo({ "exec git commit -q -m fix it": execOk("") }));
    expect(await ask("commit", { message: " fix it " })).toEqual({ ok: true, value: { branch: "main", files: 1 } });
  });

  it("push, pull and fetch run their git command and name the branch", async () => {
    start(repo({ "exec git push": execOk(""), "exec git pull --ff-only": execOk(""), "exec git fetch": execOk("") }));
    expect(await ask("push")).toEqual({ ok: true, value: { branch: "main", upstream: "origin/main" } });
    expect(await ask("pull")).toEqual({ ok: true, value: { branch: "main" } });
    expect(await ask("fetch")).toEqual({ ok: true, value: { branch: "main" } });
  });

  it("push of a branch that tracks nothing publishes it to origin", async () => {
    start(repo({
      [G("for-each-ref --format=%(upstream:short)%00%(upstream:track,nobracket) refs/heads/main")]: execOk("\0\n"),
      [G("remote")]: execOk("origin\n"),
      "exec git push --set-upstream origin main": execOk(""),
    }));
    expect(await ask("push")).toMatchObject({ ok: true, value: { branch: "main" } });
  });

  it("branches lists them; switch-branch and create-branch change the branch", async () => {
    start(repo({
      [BRANCHES]: execOk("refs/heads/main\0*\0origin/main\nrefs/heads/dev\0 \0\nrefs/remotes/origin/main\0 \0\n"),
      "exec git switch dev": execOk(""),
      "exec git switch -c feat/x": execOk(""),
    }));
    expect(await ask("branches")).toMatchObject({ ok: true, value: { current: "main", branches: [{ name: "main" }, { name: "dev" }] } });
    expect(await ask("switch-branch", { name: "dev" })).toEqual({ ok: true, value: { branch: "dev" } });
    expect(await ask("create-branch", { name: "feat/x" })).toEqual({ ok: true, value: { branch: "feat/x" } });
  });

  it("stashes: list, save, apply and drop", async () => {
    start(repo({
      [STASHES]: execOk("stash@{0}\0On main: wip\n"),
      "exec git stash push --include-untracked -m wip": execOk("Saved working directory"),
      "exec git stash apply stash@{0}": execOk(""),
      "exec git stash drop stash@{0}": execOk(""),
    }));
    expect(await ask("stashes")).toEqual({ ok: true, value: { stashes: [{ ref: "stash@{0}", text: "On main: wip" }] } });
    expect(await ask("stash-save", { message: "wip" })).toEqual({ ok: true, value: { stashes: 1 } });
    expect(await ask("stash-apply", { ref: "stash@{0}" })).toEqual({ ok: true, value: { ref: "stash@{0}" } });
    expect(await ask("stash-drop", { ref: "stash@{0}" })).toEqual({ ok: true, value: { ref: "stash@{0}" } });
  });

  it("pull-request: where the branch stands and the open pull request", async () => {
    start(repo({
      "exec gh auth status": execOk("", 0, "Logged in"),
      [G("rev-parse --abbrev-ref HEAD")]: execOk("main\n"),
      [G("rev-parse --abbrev-ref --symbolic-full-name @{u}")]: execOk("origin/main\n"),
      [G("rev-list --count @{u}..HEAD")]: execOk("1\n"),
      [G("symbolic-ref --short refs/remotes/origin/HEAD")]: execOk("origin/main\n"),
      [G("branch -r --format=%(refname:short)")]: execOk("origin/main\n"),
      "exec gh pr view main --json number,url,state": execOk('{"number":7,"url":"https://github.com/o/r/pull/7","state":"OPEN"}'),
    }));
    expect(await ask("pull-request")).toEqual({ ok: true, value: { branch: "main", base: "main", upstream: true, unpushed: 1, number: 7, url: "https://github.com/o/r/pull/7" } });
  });

  it("show opens the view", async () => {
    start(repo());
    expect(await ask("show")).toEqual({ ok: true, value: { opened: true } });
    expect(app!.calls.some((c) => c.fn === "openTab" && c.args[0] === "panel")).toBe(true);
  });

  describe("refuses, saying what to do", () => {
    it("a commit with nothing staged, an empty message, a path that is empty or a flag, a conflict and an unknown session", async () => {
      const flag = "exec git --literal-pathspecs add -- --all";
      start(repo({ [G("status --porcelain=v1 -z --untracked-files=all")]: execOk(" M a.ts\0UU c.ts\0"), [flag]: execOk("", 128, "fatal: pathspec '--all' did not match any files") }));
      expect(await ask("commit", { message: "x" })).toMatchObject({ ok: false, error: expect.stringContaining("Nothing is staged") });
      expect(await ask("commit", { message: " " })).toMatchObject({ ok: false, error: expect.stringContaining("no message") });
      expect(await ask("stage", { files: [" "] })).toMatchObject({ ok: false, error: expect.stringContaining("`files`") });
      expect(await ask("stage", { files: ["--all"] })).toMatchObject({ ok: false, error: expect.stringContaining("did not match any files") }); // a name, after `--`
      expect(await ask("discard", { files: ["a.ts", "c.ts"] })).toMatchObject({ ok: false, error: expect.stringContaining("conflict") });
      expect(host()).toEqual([]); // a.ts was not thrown away before c.ts refused
      expect(await ask("status", {}, "t-99")).toMatchObject({ ok: false, error: expect.stringContaining("t-99") });
    });

    it("a folder that is no repository says so, with git's words", async () => {
      start(repo({ [G("status --porcelain=v1 -z --untracked-files=all")]: execOk("", 128, "fatal: not a git repository") }));
      expect(await ask("status")).toMatchObject({ ok: false, error: expect.stringContaining("not a git repository") });
    });

    it("a stash or branch that does not exist, and a wrong input type", async () => {
      start(repo({ [STASHES]: execOk(""), [BRANCHES]: execOk("refs/heads/main\0*\0\n") }));
      expect(await ask("stash-drop", { ref: "stash@{3}" })).toMatchObject({ ok: false, error: expect.stringContaining("stash@{3}") });
      expect(await ask("switch-branch", { name: "-f" })).toMatchObject({ ok: false, error: expect.stringContaining("no branch") });
      expect(await ask("stage", { files: "a.ts" })).toMatchObject({ ok: false });
    });

    it("a session on another machine than the focused one", async () => {
      app = createDouble({ answers: repo(), state: { agents: [agent("t-02", "/agent", "box")], focused: agent("t-01", "/focus") } }).install();
      registerActions();
      expect(await ask("status")).toMatchObject({ ok: false, error: expect.stringContaining("box") });
    });
  });
});

describe("the manifest", () => {
  it("holds every action as the code describes it", () => {
    const toml = readFileSync(new URL("../orrery.toml", import.meta.url), "utf8").replace(/\r\n/g, "\n");
    expect(toml).toContain(toToml());
    expect(SPECS.every((s) => s.exposed && s.id.startsWith("changes."))).toBe(true);
  });
});
