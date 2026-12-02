import { afterEach, describe, expect, it } from "vitest";
import { createDouble, execOk, fail, refuse, type Double } from "@getorrery/app/testing";
import {
  combine,
  headText,
  loadChanges,
  openFile,
  parseNumstat,
  parseStatus,
  rowProps,
  rows,
  stage,
  trailing,
  type FileChange,
} from "../views/changes";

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

  // The same JSON the Rust view's test (changes-rs/src/lib.rs) checks for these rows: both views draw alike.
  it("props: a folder and a file, as the Rust view sends them", () => {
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
    "exec git --no-optional-locks status --porcelain=v1 -z": execOk(STATUS),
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
      answers: { "exec git --no-optional-locks status --porcelain=v1 -z": execOk("", 128, "fatal: not a git repository (or any of the parent directories): .git") },
    }).install();
    expect(await loadChanges("/tmp")).toEqual({
      ok: false,
      why: "This folder is not a git repository.",
      fix: "Open an agent in a git repository, or run `git init` here.",
    });
  });

  it("shows the node's refusal as it is", async () => {
    app = createDouble({
      answers: { "exec git --no-optional-locks status --porcelain=v1 -z": refuse("`changes` may not run `git`", "add \"git\" to [requires] spawn") },
    }).install();
    expect(await loadChanges("/p")).toEqual({ ok: false, why: "`changes` may not run `git`", fix: "add \"git\" to [requires] spawn" });
  });

  it("stages with `git add -- <path>`, so a path like -x is not a flag; no root read: the folder", async () => {
    app = createDouble({ answers: { "exec git add -- -x.ts": execOk("") } }).install();
    expect(await stage("/p", "-x.ts")).toEqual({ ok: true });
    expect(app.calls[1]).toEqual({ fn: "exec", args: ["git", ["add", "--", "-x.ts"], { cwd: "/p" }] });
  });

  it("an agent in repo/sub opens repo/<path> and stages from the root, reading the root once", async () => {
    app = createDouble({
      answers: { "exec git --no-optional-locks rev-parse --show-toplevel": execOk("/repo\n"), "exec git add -- src/a.ts": execOk("") },
    }).install();
    expect(await openFile("/repo/sub", { path: "src/a.ts", kind: "modified" })).toBeUndefined();
    expect(await stage("/repo/sub", "src/a.ts")).toEqual({ ok: true });
    expect(app.calls).toEqual([
      { fn: "exec", args: ["git", ["--no-optional-locks", "rev-parse", "--show-toplevel"], { cwd: "/repo/sub" }] },
      { fn: "run", args: ["open-file", ["/repo/src/a.ts", "/repo/sub"]] },
      { fn: "exec", args: ["git", ["add", "--", "src/a.ts"], { cwd: "/repo" }] },
    ]);
  });
});
