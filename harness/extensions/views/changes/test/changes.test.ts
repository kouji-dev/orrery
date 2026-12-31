import { afterEach, describe, expect, it, vi } from "vitest";
import { createDouble, execOk, fail, refuse, type Double } from "@getorrery/app/testing";
import {
  applyHunk,
  branchProblem,
  changeSize,
  combine,
  moved,
  commit,
  commitProblem,
  createBranch,
  discardAll,
  fetch,
  HUGE,
  hunkPatch,
  hunkPlace,
  loadPatch,
  loadStashes,
  loadSync,
  parseBranches,
  parseDiff,
  parsePending,
  parseStashes,
  parseTrack,
  pendingText,
  pull,
  push,
  stageAll,
  stashApply,
  stashDrop,
  stashSave,
  switchTo,
  syncText,
  unstageAll,
  type Sync,
  headText,
  loadChanges,
  openFile,
  renameFile,
  deleteFile,
  openOutside,
  badFileName,
  parseNumstat,
  parseStatus,
  rowProps,
  rows,
  loadSides,
  stage,
  stagedApart,
  unstage,
  trailing,
  type FileChange,
  phase,
} from "../views/changes";
import { handedChange } from "../views/controller";

// The controller's drawing half needs nsh; its pure part is checked here without it.
vi.mock("@getorrery/app/ui", () => ({ cleanup: () => undefined, desktop: false, effect: () => undefined, signal: () => () => undefined }));

describe("phase", () => {
  it("is loading, never a small list, until the folder's first answer", () => {
    expect(phase(undefined, undefined)).toBe("none");
    expect(phase("/r", undefined)).toBe("loading");
    expect(phase("/r", { ok: true, changes: { staged: [], unstaged: [], branch: "main" } })).toBe("ready");
    expect(phase("/r", { ok: false, why: "Not a git folder.", fix: "Run git init." })).toBe("ready");
  });
});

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
    expect(parseStatus("UU a.ts\0!! dist/x\0")).toEqual({ staged: [], unstaged: [{ path: "a.ts", kind: "conflict", conflict: "both-modified" }] });
  });

  it("reads a rename noted by add -N as one row", () => {
    expect(parseStatus(" R new.ts\0old.ts\0 M z.ts\0")).toEqual({
      staged: [],
      unstaged: [
        { path: "new.ts", from: "old.ts", kind: "renamed" },
        { path: "z.ts", kind: "modified" },
      ],
    });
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

describe("combine and trailing", () => {
  it("puts each side's counts on its side, as Row's spans", () => {
    const c = combine(parseStatus(STATUS), parseNumstat(UNSTAGED), parseNumstat(STAGED));
    expect(c.staged.map(trailing)).toEqual([[["bin", "d"]], [["+1", "ok"]]]);
    expect(c.unstaged.map(trailing)).toEqual([[["+1", "ok"]], [["+1", "ok"]], [["new", "d"]]]);
  });

  it("spans: +added in ok, ` -deleted` in er with its leading space, nothing for 0/0 or no counts", () => {
    const f = (added?: number | null, deleted?: number | null): FileChange => ({ path: "a", kind: "modified", added, deleted });
    expect(trailing(f(8, 3))).toEqual([["+8", "ok"], [" -3", "er"]]);
    expect(trailing(f(0, 40))).toEqual([[" -40", "er"]]);
    expect(trailing(f(0, 0))).toBeUndefined();
    expect(trailing(f())).toBeUndefined();
  });
});

describe("stagedApart", () => {
  const of = (status: string, path: string, counts = "") => stagedApart(combine(parseStatus(status), new Map(), parseNumstat(counts)), path)?.kind;
  it("names a version only the index holds", () => {
    expect(of("MM a.ts\0", "a.ts")).toBe("modified");
    expect(of("AD a.ts\0", "a.ts")).toBe("added");
    expect(of("AD a.ts\0", "a.ts", "0\t0\ta.ts\0")).toBe("added"); // an empty new file
    expect(of("RM a.ts\0b.ts\0", "a.ts", "2\t0\t\0b.ts\0a.ts\0")).toBe("renamed");
  });
  it("names none when the file or the last commit has it: one side only, a rename with no line changed, untracked again", () => {
    expect(of("M  a.ts\0", "a.ts")).toBeUndefined();
    expect(of(" M a.ts\0", "a.ts")).toBeUndefined();
    expect(of("RM a.ts\0b.ts\0", "a.ts", "0\t0\t\0b.ts\0a.ts\0")).toBeUndefined();
    expect(of("D  a.ts\0?? a.ts\0", "a.ts")).toBeUndefined();
  });
});

describe("headText", () => {
  it("names the branch and counts the files", () => {
    expect(headText("main", 5)).toBe("main · 5 files ");
    expect(headText("a1b2c3d", 1)).toBe("a1b2c3d · 1 file ");
  });
});

describe("rows", () => {
  const f = (path: string, from?: string): FileChange => ({ path, kind: "modified", ...(from ? { from } : {}) });
  const files = [f("src/ui/b.ts"), f("README.md"), f("src/a.ts"), f("src/ui/c.ts", "src/ui/old.ts")];
  // What Row draws from the props: `indent` spaces, the glyph, a space, the text.
  const lines = (r: ReturnType<typeof rows>) =>
    r.map((x) => {
      const p = rowProps(x, false);
      return `${" ".repeat(p.indent)}${p.glyph} ${p.text}`;
    });

  it("flat: one row per file, its whole path, in git's order; a rename reads old → new", () => {
    expect(lines(rows(files, false, new Set()))).toEqual([" M src/ui/b.ts", " M README.md", " M src/a.ts", " M src/ui/old.ts → src/ui/c.ts"]);
  });

  it("tree: a row per folder, its files indented two cells per depth; a rename by file names", () => {
    expect(lines(rows(files, true, new Set()))).toEqual([
      " M README.md",
      " ▾ src/",
      "   M a.ts",
      "   ▾ ui/",
      "     M b.ts",
      "     M old.ts → c.ts",
    ]);
  });

  it("tree: a folded folder shows ▸ and hides what is under it", () => {
    expect(lines(rows(files, true, new Set(["src/ui/"])))).toEqual([" M README.md", " ▾ src/", "   M a.ts", "   ▸ ui/"]);
    expect(lines(rows(files, true, new Set(["src/"])))).toEqual([" M README.md", " ▸ src/"]);
  });

  it("tree: an untracked folder (git's `dir/`) is one row named as git names it", () => {
    expect(lines(rows([f("src/a.ts"), f(".orrery/"), f("src/new/")], true, new Set()))).toEqual([" M .orrery/", " ▾ src/", "   M a.ts", "   M new/"]);
  });

  // The exact JSON `Row` gets for these rows.
  it("props: a folder and a file", () => {
    const c: FileChange = { path: "src/a.ts", kind: "modified", added: 8, deleted: 3 };
    const [dir, file] = rows([c], true, new Set());
    expect(JSON.stringify(rowProps(dir, false))).toBe('{"indent":1,"glyph":"▾","text":"src/","bold":true,"quiet":true,"selected":false}');
    expect(JSON.stringify(rowProps(file, true))).toBe(
      '{"indent":3,"glyph":"M","glyphTone":"at","text":"a.ts","quiet":true,"selected":true,"trailing":[["+8","ok"],[" -3","er"]]}',
    );
    expect(rowProps({ dir: false, change: { path: "x", kind: "deleted", added: 0, deleted: 0 }, name: "x", depth: 0 }, false)).not.toHaveProperty("trailing");
  });

  it("reads nothing from no files", () => {
    expect(rows([], true, new Set())).toEqual([]);
  });
});

describe("with the double", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());

  const answers = {
    "exec git --no-optional-locks status --porcelain=v1 -z --untracked-files=all": execOk(STATUS),
    "exec git --no-optional-locks diff --numstat -z": execOk(UNSTAGED),
    "exec git --no-optional-locks diff --cached --numstat -z": execOk(STAGED),
    "exec git --no-optional-locks symbolic-ref --short -q HEAD": execOk("main\n"),
  };

  it("loads a folder's changes and its branch with four git reads in that folder", async () => {
    app = createDouble({ answers }).install();
    const r = await loadChanges("/p/shop");
    expect(r.ok && r.changes.unstaged.length).toBe(3);
    expect(r.ok && r.changes.branch).toBe("main");
    expect(app.calls.map((c) => c.args[2])).toEqual([{ cwd: "/p/shop" }, { cwd: "/p/shop" }, { cwd: "/p/shop" }, { cwd: "/p/shop" }]);
  });

  it("names a detached HEAD by its short sha", async () => {
    app = createDouble({
      answers: {
        ...answers,
        "exec git --no-optional-locks symbolic-ref --short -q HEAD": execOk("", 1),
        "exec git --no-optional-locks rev-parse --short HEAD": execOk("a1b2c3d\n"),
      },
    }).install();
    const r = await loadChanges("/p");
    expect(r.ok && r.changes.branch).toBe("a1b2c3d");
  });

  it("opens a file with the shell's open-file, its absolute path and the folder", async () => {
    app = createDouble().install();
    expect(await openFile("/p/shop/", { path: "src/a.ts", kind: "modified" })).toBeUndefined();
    expect(app.calls[1]).toEqual({ fn: "run", args: ["open-file", ["/p/shop/src/a.ts", "/p/shop/"]] });
  });

  it("renames in place, deletes and opens outside by the host's file commands, and refuses a name with a slash", async () => {
    app = createDouble({
      answers: { "exec git --no-optional-locks rev-parse --show-prefix": execOk("\n"), "list /p/a.ts": fail("not a directory"), "run fs.trash": refuse("Changes may not write here.", "Grant it.") },
    }).install();
    expect(await renameFile("/p/shop/", { path: "src/a.ts", kind: "modified" }, " b.ts ")).toEqual({ ok: true });
    expect(app.calls.at(-1)).toEqual({ fn: "run", args: ["fs.rename", ["/p/shop/src/a.ts", "/p/shop/src/b.ts"]] });
    expect(await openOutside("/p", { path: "a.ts", kind: "modified" })).toEqual({ ok: true });
    expect(app.calls.at(-1)).toEqual({ fn: "run", args: ["open", ["/p/a.ts"]] });
    expect(await deleteFile("/p", { path: "a.ts", kind: "modified" })).toEqual({ ok: false, why: "Changes may not write here.", fix: "Grant it.", retry: true });
    expect(app.calls.at(-1)).toEqual({ fn: "run", args: ["fs.trash", ["/p/a.ts"]] });
    expect(badFileName("b.ts")).toBeUndefined();
    expect(badFileName(" ")).toBe("Type a name.");
    expect(badFileName("x/b.ts")).toContain("no /");
  });

  it("opens a deleted file too (Files shows what was removed), and says why a file cannot open: refused, failed", async () => {
    app = createDouble({ answers: { "run open-file": refuse("Nothing opens files.", "Install the Files extension.") } }).install();
    expect(await openFile("/p", { path: "gone.ts", kind: "deleted" })).toBe("Nothing opens files. Install the Files extension.");
    expect(app.calls.at(-1)).toEqual({ fn: "run", args: ["open-file", ["/p/gone.ts", "/p"]] });
    expect(await openFile("/p", { path: "a.ts", kind: "modified" })).toBe("Nothing opens files. Install the Files extension.");
    app.answers["run open-file"] = fail("no such file");
    expect(await openFile("/p", { path: "a.ts", kind: "modified" })).toBe("no such file");
  });

  it("says a folder is not a repository, with the fix", async () => {
    app = createDouble({
      answers: { "exec git --no-optional-locks status --porcelain=v1 -z --untracked-files=all": execOk("", 128, "fatal: not a git repository (or any of the parent directories): .git") },
    }).install();
    expect(await loadChanges("/tmp")).toEqual({
      ok: false,
      why: "This folder is not a git repository.",
      fix: "Open an agent in a git repository, or run `git init` here.",
    });
  });

  it("shows the node's refusal as it is", async () => {
    app = createDouble({
      answers: { "exec git --no-optional-locks status --porcelain=v1 -z --untracked-files=all": refuse("`changes` may not run `git`", "add \"git\" to [requires] spawn") },
    }).install();
    expect(await loadChanges("/p")).toEqual({ ok: false, why: "`changes` may not run `git`", fix: "add \"git\" to [requires] spawn" });
  });

  it("stages with `git add -- <path>`, so a path like -x is not a flag, nor a pattern; no root read: the folder", async () => {
    app = createDouble({ answers: { "exec git --literal-pathspecs add -- -x.ts": execOk("") } }).install();
    expect(await stage("/p", "-x.ts")).toEqual({ ok: true });
    expect(app.calls[1]).toEqual({ fn: "exec", args: ["git", ["--literal-pathspecs", "add", "--", "-x.ts"], { cwd: "/p" }] });
  });

  it("an agent in repo/sub opens repo/<path> and stages from the root, reading the root once", async () => {
    app = createDouble({
      answers: { "exec git --no-optional-locks rev-parse --show-toplevel": execOk("/repo\n"), "exec git --literal-pathspecs add -- src/a.ts": execOk("") },
    }).install();
    expect(await openFile("/repo/sub", { path: "src/a.ts", kind: "modified" })).toBeUndefined();
    expect(await stage("/repo/sub", "src/a.ts")).toEqual({ ok: true });
    expect(app.calls).toEqual([
      { fn: "exec", args: ["git", ["--no-optional-locks", "rev-parse", "--show-toplevel"], { cwd: "/repo/sub" }] },
      { fn: "run", args: ["open-file", ["/repo/src/a.ts", "/repo/sub"]] },
      { fn: "exec", args: ["git", ["--literal-pathspecs", "add", "--", "src/a.ts"], { cwd: "/repo" }] },
    ]);
  });
});

describe("unstage and the two sides of a change", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const ROOT = "exec git --no-optional-locks rev-parse --show-toplevel";

  it("unstages with `git reset -q -- <path>` at the root", async () => {
    app = createDouble({ answers: { [ROOT]: execOk("/u\n"), "exec git --literal-pathspecs reset -q -- a.ts": execOk("") } }).install();
    expect(await unstage("/u", "a.ts")).toEqual({ ok: true });
    app.answers["exec git --literal-pathspecs reset -q -- a.ts"] = execOk("", 128, "fatal: not a git repository");
    expect(await unstage("/u", "a.ts")).toMatchObject({ ok: false, why: "This folder is not a git repository." });
  });

  it("reads a staged change as the last commit against the index", async () => {
    app = createDouble({
      answers: {
        [ROOT]: execOk("/s\n"),
        "exec git --no-optional-locks show HEAD:a.ts --": execOk("one\r\n"),
        "exec git --no-optional-locks show :a.ts --": execOk("two\n"),
      },
    }).install();
    expect(await loadSides("/s", { path: "a.ts", kind: "modified" }, true)).toEqual({ ok: true, old: "one\n", new: "two\n" });
  });

  it("reads an unstaged change as the index against the file, and an untracked file against nothing", async () => {
    app = createDouble({
      answers: { [ROOT]: execOk("/w\n"), "exec git --no-optional-locks show :a.ts --": execOk("old\n"), "read /w/a.ts": "new\n", "read /w/n.ts": "fresh\n" },
    }).install();
    expect(await loadSides("/w", { path: "a.ts", kind: "modified" }, false)).toEqual({ ok: true, old: "old\n", new: "new\n" });
    expect(await loadSides("/w", { path: "n.ts", kind: "untracked" }, false)).toEqual({ ok: true, old: "", new: "fresh\n" });
    expect(await loadSides("/w", { path: "a.ts", kind: "deleted" }, false)).toEqual({ ok: true, old: "old\n", new: "" });
  });

  it("an untracked folder (git's `dir/`) is no file: its sides are empty and the folder is never read as one", async () => {
    app = createDouble({ answers: { "exec git --no-optional-locks rev-parse --show-toplevel": execOk("/u\n") } }).install();
    expect(await loadSides("/u", { path: "docs/roadmap/", kind: "untracked" }, false)).toEqual({ ok: true, old: "", new: "" });
    expect(await changeSize("/u", { path: "docs/roadmap/", kind: "untracked" }, false)).toBe(0);
    expect(app.calls.filter((c) => c.fn === "readTextFile")).toEqual([]);
  });

  it("says why for a binary file or a refused read", async () => {
    app = createDouble({
      answers: { [ROOT]: execOk("/b\n"), "exec git --no-optional-locks show :x.bin --": execOk("a\0b"), "read /b/x.bin": "a\0c", "read /b/y.ts": refuse("may not read", "add it to [requires] read") },
    }).install();
    expect(await loadSides("/b", { path: "x.bin", kind: "modified" }, false)).toMatchObject({ ok: false, why: "This is a binary file." });
    expect(await loadSides("/b", { path: "y.ts", kind: "untracked" }, false)).toEqual({ ok: false, why: "may not read", fix: "add it to [requires] read" });
  });
});

describe("the branch against its remote", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const TRACK = "exec git --no-optional-locks for-each-ref --format=%(upstream:short)%00%(upstream:track,nobracket) refs/heads/main";
  const PENDING = "exec git --no-optional-locks rev-parse --revs-only --symbolic MERGE_HEAD REBASE_HEAD CHERRY_PICK_HEAD";

  it("reads ahead, behind, gone and no upstream", () => {
    expect(parseTrack("origin/main\0ahead 2, behind 1\n")).toEqual({ upstream: "origin/main", ahead: 2, behind: 1, gone: false });
    expect(parseTrack("origin/x\0gone\n")).toMatchObject({ gone: true, ahead: 0 });
    expect(parseTrack("\0\n")).toEqual({ upstream: "", ahead: 0, behind: 0, gone: false });
  });

  it("badges: ↑↓, no upstream, gone, nothing in step or detached", () => {
    const s = (o: Partial<Sync>): Sync => ({ upstream: "origin/main", ahead: 0, behind: 0, gone: false, pending: "", ...o });
    expect(syncText(s({ ahead: 2, behind: 1 }))).toBe("↑2 ↓1");
    expect(syncText(s({}))).toBe("");
    expect(syncText(s({ upstream: "" }))).toBe("no upstream");
    expect(syncText(s({ gone: true }))).toBe("upstream gone");
    expect(syncText(s({ ahead: 3 }), true)).toBe("");
  });

  it("names a merge or rebase half done, and says how to end it", async () => {
    app = createDouble({ answers: { [TRACK]: execOk("origin/main\0behind 4\n"), [PENDING]: execOk("MERGE_HEAD\n") } }).install();
    expect(await loadSync("/p", "main")).toEqual({ upstream: "origin/main", ahead: 0, behind: 4, gone: false, pending: "merge" });
    expect(parsePending("REBASE_HEAD\n")).toBe("rebase");
    expect(pendingText("merge")?.fix).toMatch(/git merge --abort/);
    expect(pendingText("")).toBeUndefined();
  });

  it("asks nothing about the upstream of a detached HEAD", async () => {
    app = createDouble({ answers: { [PENDING]: execOk("") } }).install();
    expect(await loadSync("/p", "a1b2c3d", true)).toMatchObject({ upstream: "", pending: "" });
    expect(app.calls).toHaveLength(1);
  });

  it("marks a detached HEAD on the changes", async () => {
    app = createDouble({
      answers: {
        "exec git --no-optional-locks status --porcelain=v1 -z --untracked-files=all": execOk(""),
        "exec git --no-optional-locks diff --numstat -z": execOk(""),
        "exec git --no-optional-locks diff --cached --numstat -z": execOk(""),
        "exec git --no-optional-locks symbolic-ref --short -q HEAD": execOk("", 1),
        "exec git --no-optional-locks rev-parse --short HEAD": execOk("a1b2c3d\n"),
      },
    }).install();
    expect(await loadChanges("/p")).toMatchObject({ ok: true, changes: { branch: "a1b2c3d", detached: true } });
  });
});

describe("actions", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const ROOT = "exec git --no-optional-locks rev-parse --show-toplevel";
  const at = (answers: Record<string, unknown>) => (app = createDouble({ answers: { [ROOT]: execOk("/r\n"), ...answers } }).install());
  const ran = () => app!.calls.filter((c) => c.fn === "exec").map((c) => (c.args[1] as string[]).join(" "));

  it("stages and unstages everything", async () => {
    at({ "exec git add --all": execOk(""), "exec git reset -q -- .": execOk("") });
    expect(await stageAll("/r")).toEqual({ ok: true });
    expect(await unstageAll("/r")).toEqual({ ok: true });
    expect(ran()).toContain("add --all");
    expect(ran()).toContain("reset -q -- .");
  });

  it("discards everything with reset --hard, then clean", async () => {
    at({ "exec git reset --hard -q": execOk(""), "exec git clean -f -d -q": execOk("") });
    expect(await discardAll("/r")).toEqual({ ok: true });
    expect(ran().slice(-2)).toEqual(["reset --hard -q", "clean -f -d -q"]);
  });

  it("refuses an empty message or nothing staged, with what to do; an amend may keep the message", () => {
    expect(commitProblem("  ", 2, false)?.why).toBe("The commit has no message.");
    expect(commitProblem("fix", 0, false)?.fix).toMatch(/Stage the files/);
    expect(commitProblem("", 0, true)).toBeUndefined();
    expect(commitProblem("", 0, true, "rebase")?.why).toMatch(/rebase is in progress/);
    expect(commitProblem("merge it", 0, false, "merge")).toBeUndefined();
  });

  it("commits with -m, amends with --amend, keeps the last message with --no-edit", async () => {
    at({ "exec git commit -q -m fix: retry": execOk(""), "exec git commit -q --amend --no-edit": execOk("") });
    expect(await commit("/r", " fix: retry ", false)).toEqual({ ok: true });
    expect(await commit("/r", "", true)).toEqual({ ok: true });
  });

  it("says who git wants to be, with the fix", async () => {
    at({ "exec git commit -q -m x": execOk("", 128, "Author identity unknown\n\n*** Please tell me who you are.") });
    expect(await commit("/r", "x")).toMatchObject({ ok: false, fix: expect.stringMatching(/git config --global user.name/) });
  });

  it("pushes plainly, never forced; sets the upstream on origin when asked", async () => {
    at({ "exec git push": execOk(""), "exec git --no-optional-locks remote": execOk("upstream\norigin\n"), "exec git push --set-upstream origin feat/x": execOk("") });
    expect(await push("/r", "feat/x")).toEqual({ ok: true });
    expect(await push("/r", "feat/x", { setUpstream: true })).toEqual({ ok: true });
    expect(ran().some((a) => /force|-f\b/.test(a))).toBe(false);
  });

  it("push: refuses a detached HEAD and a repo with no remote; says what to do when git has no upstream or is offline", async () => {
    at({ "exec git --no-optional-locks remote": execOk(""), "exec git push": execOk("", 128, "fatal: The current branch x has no upstream branch.") });
    expect(await push("/r", "a1b2c3d", { detached: true })).toMatchObject({ ok: false, why: "HEAD is not on a branch." });
    expect(await push("/r", "x", { setUpstream: true })).toMatchObject({ ok: false, why: "This repository has no remote." });
    expect(await push("/r", "x")).toMatchObject({ ok: false, why: "fatal: The current branch x has no upstream branch.", fix: expect.stringMatching(/Set upstream/) });
    app!.answers["exec git push"] = execOk("", 128, "fatal: unable to access 'https://h/x.git/': Could not resolve host: h");
    expect(await push("/r", "x")).toMatchObject({ ok: false, fix: expect.stringMatching(/offline/) });
    app!.answers["exec git push"] = execOk("", 1, " ! [rejected]        x -> x (fetch first)");
    expect(await push("/r", "x")).toMatchObject({ fix: expect.stringMatching(/pull first/) });
  });

  it("pulls fast-forward only, and fetches", async () => {
    at({ "exec git pull --ff-only": execOk("", 128, "fatal: Not possible to fast-forward, aborting."), "exec git fetch": execOk("") });
    expect(await pull("/r")).toMatchObject({ ok: false, fix: expect.stringMatching(/merge or rebase/) });
    expect(await fetch("/r")).toEqual({ ok: true });
  });
});

describe("branches", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());

  it("lists local branches, the current one marked, then remote ones no local has", () => {
    const out = "refs/heads/main\0*\nrefs/heads/feat/x\0 \nrefs/remotes/origin/HEAD\0 \nrefs/remotes/origin/main\0 \nrefs/remotes/origin/fix/y\0 \n";
    expect(parseBranches(out)).toEqual([
      { name: "main", current: true, onRemote: "origin" },
      { name: "feat/x", current: false },
      { name: "fix/y", current: false, remote: "origin" },
    ]);
  });

  it("refuses an empty, invalid or taken name before git runs", () => {
    const have = [{ name: "main", current: true }];
    expect(branchProblem(" ", have)?.why).toBe("The branch has no name.");
    expect(branchProblem("a b", have)?.why).toMatch(/not a valid branch name/);
    expect(branchProblem("-x", have)?.why).toMatch(/not a valid/);
    expect(branchProblem("main", have)?.why).toMatch(/exists already/);
    expect(branchProblem("feat/ok", have)).toBeUndefined();
  });

  it("switches and creates; a switch that would lose changes says what to do", async () => {
    app = createDouble({
      answers: {
        "exec git --no-optional-locks rev-parse --show-toplevel": execOk("/r\n"),
        "exec git switch -c feat/new": execOk(""),
        "exec git switch main": execOk("", 1, "error: Your local changes to the following files would be overwritten by checkout:\n\ta.ts"),
      },
    }).install();
    expect(await createBranch("/r", " feat/new ")).toEqual({ ok: true });
    expect(await switchTo("/r", "main")).toMatchObject({ ok: false, fix: expect.stringMatching(/Commit or stash/) });
  });
});

describe("stash", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const ROOT = "exec git --no-optional-locks rev-parse --show-toplevel";

  it("lists, saves with untracked files, applies and drops", async () => {
    app = createDouble({
      answers: {
        [ROOT]: execOk("/r\n"),
        "exec git --no-optional-locks stash list --format=%gd%x00%s": execOk("stash@{0}\0On main: wip\nstash@{1}\0WIP on main: abc x\n"),
        "exec git stash push --include-untracked -m wip": execOk("Saved working directory"),
        "exec git stash apply stash@{1}": execOk(""),
        "exec git stash drop stash@{0}": execOk(""),
      },
    }).install();
    expect(await loadStashes("/r")).toEqual({ ok: true, stashes: [{ ref: "stash@{0}", text: "On main: wip" }, { ref: "stash@{1}", text: "WIP on main: abc x" }] });
    expect(await stashSave("/r", " wip ")).toEqual({ ok: true });
    expect(await stashApply("/r", "stash@{1}")).toEqual({ ok: true });
    expect(await stashDrop("/r", "stash@{0}")).toEqual({ ok: true });
  });

  it("says when there is nothing to stash (git exits 0)", async () => {
    app = createDouble({ answers: { [ROOT]: execOk("/r\n"), "exec git stash push --include-untracked": execOk("No local changes to save\n") } }).install();
    expect(await stashSave("/r", "")).toMatchObject({ ok: false, why: "There are no changes to stash." });
  });

  it("reads no stashes from an empty list", () => {
    expect(parseStashes("")).toEqual([]);
  });
});

describe("hunks", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const DIFF = "diff --git a/a.ts b/a.ts\nindex 1..2 100644\n--- a/a.ts\n+++ b/a.ts\n@@ -1,2 +1,2 @@\n-one\r\n+uno\r\n two\r\n@@ -10 +10,3 @@ fn\n ten\n+eleven\n+twelve\n";

  it("splits a diff into its head and hunks, keeping \\r", () => {
    const p = parseDiff(DIFF);
    expect(p.head).toHaveLength(4);
    expect(p.hunks.map((h) => h[0])).toEqual(["@@ -1,2 +1,2 @@", "@@ -10 +10,3 @@ fn"]);
    expect(p.hunks[0][1]).toBe("-one\r");
    expect(p.binary).toBe(false);
    expect(hunkPatch(p, 1)).toBe("diff --git a/a.ts b/a.ts\nindex 1..2 100644\n--- a/a.ts\n+++ b/a.ts\n@@ -10 +10,3 @@ fn\n ten\n+eleven\n+twelve\n");
  });

  it("places a hunk by its lines in the new file; marks a binary diff", () => {
    expect(hunkPlace("@@ -10 +10,3 @@ fn")).toBe("lines 10–12");
    expect(hunkPlace("@@ -1 +1 @@")).toBe("line 1");
    expect(parseDiff("diff --git a/x b/x\nBinary files a/x and b/x differ\n").binary).toBe(true);
    expect(parseDiff("")).toEqual({ head: [], hunks: [], binary: false });
  });

  it("stages a hunk: the patch in the git folder, then git apply --cached; unstage -R; discard on the file", async () => {
    app = createDouble({
      answers: {
        "exec git --no-optional-locks rev-parse --show-toplevel": execOk("/r\n"),
        "exec git --no-optional-locks rev-parse --absolute-git-dir": execOk("/r/.git\n"),
        "exec git apply --cached --whitespace=nowarn /r/.git/orrery-hunk.patch": execOk(""),
        "exec git apply --cached -R --whitespace=nowarn /r/.git/orrery-hunk.patch": execOk(""),
        "exec git apply -R --whitespace=nowarn /r/.git/orrery-hunk.patch": execOk("", 1, "error: patch failed: a.ts:10\nerror: a.ts: patch does not apply"),
      },
    }).install();
    const p = parseDiff(DIFF);
    expect(await applyHunk("/r", p, 0, "stage")).toEqual({ ok: true });
    expect(app.writes[0]).toEqual({ path: "/r/.git/orrery-hunk.patch", text: hunkPatch(p, 0) });
    expect(await applyHunk("/r", p, 0, "unstage")).toEqual({ ok: true });
    expect(await applyHunk("/r", p, 1, "discard")).toMatchObject({ ok: false, fix: expect.stringMatching(/press r/) });
  });

  it("a hunk whose patch cannot be written says why", async () => {
    app = createDouble({
      answers: {
        "exec git --no-optional-locks rev-parse --show-toplevel": execOk("/w\n"),
        "exec git --no-optional-locks rev-parse --absolute-git-dir": execOk("/elsewhere/.git/worktrees/w\n"),
        "write /elsewhere/.git/worktrees/w/orrery-hunk.patch": refuse("`changes` may not write there", "allow it"),
      },
    }).install();
    expect(await applyHunk("/w", parseDiff(DIFF), 0, "stage")).toEqual({ ok: false, why: "`changes` may not write there", fix: "allow it" });
  });

  it("loads a file's hunks; an untracked file has none (it is staged whole)", async () => {
    app = createDouble({
      answers: {
        "exec git --no-optional-locks rev-parse --show-toplevel": execOk("/r\n"),
        "exec git --no-optional-locks --literal-pathspecs diff --cached --no-color --no-ext-diff -M -- old.ts a.ts": execOk(DIFF),
      },
    }).install();
    expect(await loadPatch("/r", { path: "a.ts", from: "old.ts", kind: "renamed" }, true)).toMatchObject({ ok: true, patch: { hunks: [expect.anything(), expect.anything()] } });
    expect(await loadPatch("/r", { path: "n.ts", kind: "untracked" }, false)).toEqual({ ok: true, patch: { head: [], hunks: [], binary: false } });
  });

  it("does not draw a change over 1 MB, and says so", async () => {
    app = createDouble({
      answers: {
        "exec git --no-optional-locks rev-parse --show-toplevel": execOk("/h\n"),
        "exec git --no-optional-locks cat-file -s :big.json": execOk("10\n"),
        "list /h/data": [{ name: "big.json", kind: "file", size: 2 * 1024 * 1024 }],
      },
    }).install();
    expect(await changeSize("/h", { path: "data/big.json", kind: "modified" }, false)).toBeGreaterThan(HUGE);
    app.answers["exec git --no-optional-locks cat-file -s :data/big.json"] = execOk("10\n");
    expect(await loadSides("/h", { path: "data/big.json", kind: "modified" }, false)).toMatchObject({ ok: false, why: "This file is over 1 MB: its change is not drawn." });
  });
});

describe("handedChange: a file the Files tree hands over", () => {
  const c = {
    branch: "main",
    staged: [{ path: "src/a.ts", kind: "modified" as const }],
    unstaged: [
      { path: "src/a.ts", kind: "modified" as const },
      { path: "a.ts", kind: "modified" as const },
      { path: "docs/new.md", kind: "untracked" as const },
    ],
  };
  it("matches the absolute path to git's, unstaged first, whatever the slashes and case", () => {
    expect(handedChange(c, String.raw`C:\Code\Shop\SRC\a.ts`)).toEqual({ staged: false, path: "src/a.ts" });
    expect(handedChange(c, "/home/me/shop/docs/new.md")).toEqual({ staged: false, path: "docs/new.md" });
  });
  it("takes the longest path it ends with", () => {
    expect(handedChange(c, "/r/a.ts")).toEqual({ staged: false, path: "a.ts" });
  });
  it("a staged-only change, and none at all", () => {
    expect(handedChange({ ...c, unstaged: [] }, "/r/src/a.ts")).toEqual({ staged: true, path: "src/a.ts" });
    expect(handedChange(c, "/r/src/b.ts")).toBeUndefined();
  });
});

describe("moved", () => {
  it("moves a file between the lists at once, an untracked one staged as added", () => {
    const c = { branch: "main", staged: [{ path: "a.ts", kind: "modified" as const }], unstaged: [{ path: "c.ts", kind: "untracked" as const }, { path: "b.ts", kind: "modified" as const }] };
    const m = moved(c, ["c.ts"], true);
    expect(m.staged).toEqual([{ path: "a.ts", kind: "modified" }, { path: "c.ts", kind: "added" }]);
    expect(m.unstaged.map((f) => f.path)).toEqual(["b.ts"]);
    expect(moved(m, ["a.ts"], false).unstaged.map((f) => f.path)).toEqual(["a.ts", "b.ts"]);
    expect(moved(c, ["z.ts"], true)).toEqual(c);
  });
});
