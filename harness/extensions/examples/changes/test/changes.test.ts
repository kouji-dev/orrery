import { afterEach, describe, expect, it } from "vitest";
import { createDouble, execOk, refuse, type Double } from "@getorrery/app/testing";
import { combine, countsText, loadChanges, parseNumstat, parseStatus, stage } from "../views/changes";

// Captured from git 2.x on a repo with a staged rename, a staged binary, a path with a space and a
// non-ASCII untracked file.
const STATUS = "A  bin.dat\0RM new.txt\0old.txt\0 M sp ace.txt\0?? unt é.txt\0";
const UNSTAGED = "1\t0\tnew.txt\x001\t0\tsp ace.txt\0";
const STAGED = "-\t-\tbin.dat\x001\t0\t\0old.txt\0new.txt\0";

describe("parseStatus", () => {
  it("splits staged and unstaged, keeps a rename's source and the untracked file", () => {
    expect(parseStatus(STATUS)).toEqual({
      staged: [
        { path: "bin.dat", kind: "added" },
        { path: "new.txt", from: "old.txt", kind: "renamed" },
      ],
      unstaged: [
        { path: "new.txt", kind: "modified" },
        { path: "sp ace.txt", kind: "modified" },
        { path: "unt é.txt", kind: "untracked" },
      ],
    });
  });

  it("lists a conflict once, unstaged, and skips ignored files", () => {
    expect(parseStatus("UU a.ts\0!! dist/x\0")).toEqual({ staged: [], unstaged: [{ path: "a.ts", kind: "conflict" }] });
  });

  it("reads nothing from an empty status", () => {
    expect(parseStatus("")).toEqual({ staged: [], unstaged: [] });
  });
});

describe("parseNumstat", () => {
  it("counts lines, keys a rename by its new path, and marks a binary", () => {
    expect(parseNumstat(STAGED)).toEqual(
      new Map([
        ["bin.dat", { added: null, deleted: null }],
        ["new.txt", { added: 1, deleted: 0 }],
      ]),
    );
    expect(parseNumstat(UNSTAGED).get("sp ace.txt")).toEqual({ added: 1, deleted: 0 });
  });
});

describe("combine and countsText", () => {
  it("puts each side's counts on its side", () => {
    const c = combine(parseStatus(STATUS), parseNumstat(UNSTAGED), parseNumstat(STAGED));
    expect(c.staged.map(countsText)).toEqual(["binary", "+1 −0"]);
    expect(c.unstaged.map(countsText)).toEqual(["+1 −0", "+1 −0", "new"]);
  });
});

describe("with the double", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());

  const answers = {
    "exec git status --porcelain=v1 -z": execOk(STATUS),
    "exec git diff --numstat -z": execOk(UNSTAGED),
    "exec git diff --cached --numstat -z": execOk(STAGED),
  };

  it("loads a folder's changes with three git reads in that folder", async () => {
    app = createDouble({ answers }).install();
    const r = await loadChanges("/p/shop");
    expect(r.ok && r.changes.unstaged.length).toBe(3);
    expect(app.calls.map((c) => c.args[2])).toEqual([{ cwd: "/p/shop" }, { cwd: "/p/shop" }, { cwd: "/p/shop" }]);
  });

  it("says a folder is not a repository, with the fix", async () => {
    app = createDouble({
      answers: { "exec git status --porcelain=v1 -z": execOk("", 128, "fatal: not a git repository (or any of the parent directories): .git") },
    }).install();
    expect(await loadChanges("/tmp")).toEqual({
      ok: false,
      why: "This folder is not a git repository.",
      fix: "Open an agent in a git repository, or run `git init` here.",
    });
  });

  it("shows the node's refusal as it is", async () => {
    app = createDouble({
      answers: { "exec git status --porcelain=v1 -z": refuse("`changes` may not run `git`", "add \"git\" to [requires] spawn") },
    }).install();
    expect(await loadChanges("/p")).toEqual({ ok: false, why: "`changes` may not run `git`", fix: "add \"git\" to [requires] spawn" });
  });

  it("stages with `git add -- <path>`, so a path like -x is not a flag", async () => {
    app = createDouble({ answers: { "exec git add -- -x.ts": execOk("") } }).install();
    expect(await stage("/p", "-x.ts")).toEqual({ ok: true });
    expect(app.calls[0]).toEqual({ fn: "exec", args: ["git", ["add", "--", "-x.ts"], { cwd: "/p" }] });
  });
});
