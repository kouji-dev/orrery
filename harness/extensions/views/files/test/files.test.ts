import { afterEach, describe, expect, it } from "vitest";
import type { Agent } from "@getorrery/app";
import { createDouble, execOk, fail, refuse, type Double } from "@getorrery/app/testing";
import {
  apart,
  changedCount,
  changedLines,
  checkDisk,
  foundText,
  gitPath,
  hasChanges,
  isDeleted,
  isDir,
  isModified,
  join,
  hasLongLine,
  lineAt,
  LONG_DIFF_LINE,
  LONG_LINE,
  loadChangedLines,
  loadCommitted,
  loadDir,
  loadFile,
  nextChange,
  loadStatus,
  NO_STATUS,
  EDITOR,
  OLD_APP,
  OPEN_FILE,
  openInPane,
  openOf,
  ownerOf,
  parentOf,
  sessionAt,
  parsePorcelain,
  problem,
  readChange,
  relative,
  markOf,
  samePath,
  saveText,
  serialByKey,
  serveOpenFile,
  sortEntries,
  statusOf,
  toDisk,
  toItems,
  tooMany,
  type Listing,
} from "../views/files";

describe("paths", () => {
  it("joins with the separator the folder uses", () => {
    expect(join("/p/shop", "a.ts")).toBe("/p/shop/a.ts");
    expect(join("C:\\p\\shop", "a.ts")).toBe("C:\\p\\shop\\a.ts");
    expect(join("C:/p/shop/", "a.ts")).toBe("C:/p/shop/a.ts");
  });
  it("finds the parent and the path inside the root", () => {
    expect(parentOf("/p/shop/src/a.ts")).toBe("/p/shop/src");
    expect(relative("/p/shop", "/p/shop/src/a.ts")).toBe("src/a.ts");
    expect(relative("/p/shop", "/p/shopping/a.ts")).toBe("/p/shopping/a.ts");
    // Windows: git names the path with `/` and its own case of the drive; the agent's folder may use `\`.
    expect(relative("c:\\p\\shop", "C:/p/shop/src/a.ts")).toBe("src/a.ts");
    expect(relative("C:/p/shop/", "C:/p/shop/a.ts")).toBe("a.ts");
    expect(relative("C:/p/shop", "C:/p/shopping/a.ts")).toBe("C:/p/shopping/a.ts");
  });
  it("samePath: a Windows path in another case or slash is one file; a / path is not", () => {
    expect(samePath("C:\\p\\Shop\\a.ts", "c:/P/shop/A.ts")).toBe(true);
    expect(samePath("C:/p/a.ts", "C:/p/b.ts")).toBe(false);
    expect(samePath("/p/a.ts", "/p/A.ts")).toBe(false);
    expect(samePath("\\\\srv\\p\\a.ts", "\\\\srv\\p\\A.ts")).toBe(false);
  });
});

describe("sortEntries and toItems", () => {
  const listings = new Map<string, Listing>([
    ["/p", { ok: true, entries: sortEntries([
      { name: "b.ts", kind: "file" },
      { name: ".git", kind: "dir" },
      { name: "src", kind: "dir" },
      { name: "a.ts", kind: "file" },
      { name: "empty", kind: "dir" },
    ]) }],
    ["/p/empty", { ok: true, entries: [] }],
  ]);

  it("puts folders first, by name, and leaves .git out", () => {
    const top = listings.get("/p");
    expect(top?.ok && top.entries.map((e) => e.name)).toEqual(["empty", "src", "a.ts", "b.ts"]);
  });

  it("labels by name only (the row draws the arrow), holds … in a folder not read yet, and (empty) in an empty one", () => {
    const items = toItems("/p", listings);
    expect(items.map((i) => i.label)).toEqual(["empty/", "src/", "a.ts", "b.ts"]);
    expect(items[0].children).toEqual([{ id: "/p/empty\0empty", label: "(empty)", children: [], disabled: true }]);
    expect(items[1].children[0]).toMatchObject({ label: "…", disabled: true });
    expect(items[2]).toEqual({ id: "/p/a.ts", label: "a.ts", children: [] });
  });

  it("shows a folder's refusal as a row", () => {
    const items = toItems("/p", new Map([["/p", { ok: false, why: "may not read", fix: "add it" }]]));
    expect(items).toEqual([{ id: "/p\0✗", label: "✗ may not read", children: [], disabled: true }]);
  });

  it("tells folders from files by their parent's read", () => {
    expect(isDir("/p/src", listings)).toBe(true);
    expect(isDir("/p/a.ts", listings)).toBe(false);
    expect(isDir("/q/x", listings)).toBe(false);
  });
});

describe("markOf", () => {
  const e = (id: string, folder: boolean) => ({ id, folder });

  it("ends a changed file with its letter and a folder holding a change with ●", () => {
    const s = parsePorcelain(" M src/a.ts\0?? new.txt\0");
    expect(markOf(e("/p/src/a.ts", false), "/p", s)).toBe("M");
    expect(markOf(e("/p/src", true), "/p", s)).toBe("●");
    expect(markOf(e("/p/new.txt", false), "/p", s)).toBe("?");
    expect(markOf(e("/p/b.ts", false), "/p", s)).toBe("");
    expect(markOf(e("/p/src\0…", false), "/p", s)).toBe("");
    expect(markOf(e("/p/src", true), "/p", NO_STATUS)).toBe("");
  });

  it("matches Windows paths to git's", () => {
    const s = parsePorcelain(" M src/a.ts\0");
    expect(gitPath("C:\\p", "C:\\p\\src\\a.ts")).toBe("src/a.ts");
    expect(markOf(e("C:\\p\\src\\a.ts", false), "C:\\p", s)).toBe("M");
  });
});

describe("parsePorcelain", () => {
  it("maps each path to one letter, the worktree's over the index's", () => {
    const s = parsePorcelain(" M a.ts\0M  b.ts\0MD c.ts\0A  d.ts\0 D e.ts\0?? f.ts\0UU g.ts\0!! h.log\0 T i\0");
    expect([...s.files]).toEqual([
      ["a.ts", "M"],
      ["b.ts", "M"],
      ["c.ts", "D"],
      ["d.ts", "A"],
      ["e.ts", "D"],
      ["f.ts", "?"],
      ["g.ts", "U"],
      ["i", "M"],
    ]);
  });

  it("marks a rename's new path and skips its old one", () => {
    const s = parsePorcelain("R  new.ts\0old.ts\0 M z.ts\0");
    expect([...s.files]).toEqual([["new.ts", "R"], ["z.ts", "M"]]);
  });

  it("collects every folder above a change", () => {
    const s = parsePorcelain(" M src/ui/a.ts\0");
    expect(hasChanges("src", s)).toBe(true);
    expect(hasChanges("src/ui", s)).toBe(true);
    expect(hasChanges("docs", s)).toBe(false);
  });

  it("marks an untracked folder, and what is inside it", () => {
    const s = parsePorcelain("?? out/\0");
    expect(statusOf("out", s)).toBe("?");
    expect(statusOf("out/x/y.js", s)).toBe("?");
    expect(statusOf("output", s)).toBeUndefined();
  });

  it("keeps the paths inside the agent's folder, from the repository's top", () => {
    const s = parsePorcelain(" M app/src/a.ts\0 M lib/b.ts\0", "app/");
    expect([...s.files]).toEqual([["src/a.ts", "M"]]);
  });

  it("reads nothing from empty output", () => {
    expect(parsePorcelain("").files.size).toBe(0);
  });
});

describe("serialByKey", () => {
  it("runs one read per folder at a time, and one more for every call that came meanwhile", async () => {
    const runs: string[] = [];
    let release!: () => void;
    const read = serialByKey(async (k) => {
      runs.push(k);
      if (runs.length === 1) await new Promise<void>((r) => (release = r));
    });
    const first = read("/p");
    void read("/p");
    void read("/p");
    void read("/q");
    release();
    await first;
    expect(runs).toEqual(["/p", "/q", "/p"]);
  });
});

describe("with the double", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());

  it("reads a folder sorted", async () => {
    app = createDouble({ answers: { "list /p": [{ name: "z", kind: "file" }, { name: "a", kind: "dir" }] } }).install();
    expect(await loadDir("/p")).toEqual({ ok: true, entries: [{ name: "a", kind: "dir" }, { name: "z", kind: "file" }] });
  });

  it("shows the node's refusal, and a lost machine with the fix", async () => {
    app = createDouble({ answers: { "list /p": refuse("`files` may not read /p", "add \"workspace\" to [requires] read") } }).install();
    expect(await loadDir("/p")).toEqual({ ok: false, why: "`files` may not read /p", fix: "add \"workspace\" to [requires] read" });
    app.answers["read /p/a"] = fail("not connected");
    expect(await loadFile("/p/a")).toMatchObject({ ok: false, why: "not connected", fix: expect.stringContaining("press r") });
  });

  it("reads git status in the folder, and shows no marks outside a repository or when git is refused", async () => {
    app = createDouble({
      answers: {
        "exec git rev-parse --show-prefix": execOk("sub/\n"),
        "exec git --no-optional-locks status --untracked-files=normal --ignored=matching --porcelain=v1 -z": execOk(" M sub/a.ts\0!! sub/dist/\0!! sub/.venv/.gitignore\0!! sub/lib/.gitignore\0"),
        "exec git ls-files -z -- .venv lib": execOk("lib/a.ts\0"),
        "exec git --no-optional-locks diff --numstat -z HEAD": execOk("3\t1\tsub/a.ts\0"),
      },
    }).install();
    const s = await loadStatus("/r/sub");
    expect([...s.files]).toEqual([["a.ts", "M"]]);
    expect([...s.ignored]).toEqual(["dist", ".venv/.gitignore", "lib/.gitignore", ".venv"]);
    expect(s.counts.get("a.ts")).toEqual({ add: 3, del: 1 });
    // No first commit (the diff fails): the marks without counts.
    app.answers["exec git --no-optional-locks diff --numstat -z HEAD"] = execOk("", 128, "fatal: bad revision 'HEAD'");
    expect((await loadStatus("/r/sub")).counts.size).toBe(0);
    app.answers["exec git rev-parse --show-prefix"] = execOk("", 128, "fatal: not a git repository");
    expect(await loadStatus("/r/sub")).toBe(NO_STATUS);
    app.answers["exec git rev-parse --show-prefix"] = refuse("`files` may not run git", "accept again");
    expect(await loadStatus("/r/sub")).toBe(NO_STATUS);
  });

  it("reads a text file, and refuses a binary one", async () => {
    app = createDouble({ answers: { "read /p/a.ts": "const a = 1;\n", "read /p/x.png": "\x89PNG\0\0" } }).install();
    expect(await loadFile("/p/a.ts")).toEqual({ ok: true, text: "const a = 1;\n" });
    expect(await loadFile("/p/x.png")).toMatchObject({ ok: false, why: "This looks like a binary file." });
  });

  it("saves the buffer with the file's line endings, and shows a refused save with its fix", async () => {
    app = createDouble().install();
    const base = "a\r\nb\r\n";
    expect(await saveText("/p/a.ts", toDisk("a\nb\nc", base))).toEqual({ ok: true });
    expect(app.writes).toEqual([{ path: "/p/a.ts", text: "a\r\nb\r\nc\r\n" }]);
    app.answers["write /p/a.ts"] = refuse("`files` may not write /p/a.ts", "add \"workspace\" to [requires] write");
    expect(await saveText("/p/a.ts", "x")).toEqual({ ok: false, why: "`files` may not write /p/a.ts", fix: "add \"workspace\" to [requires] write" });
    app.answers["write /p/a.ts"] = fail("not connected");
    expect(await saveText("/p/a.ts", "x")).toMatchObject({ ok: false, why: "not connected", fix: expect.stringContaining("ctrl+s") });
  });

  it("reloads a clean buffer on a change, never one with edits", async () => {
    app = createDouble({ answers: { "read /p/a.ts": "new\n" } }).install();
    expect(await readChange("/p/a.ts", () => ({ base: "old\n", text: "old\n" }))).toEqual({ ok: true, text: "new\n" });
    expect(await readChange("/p/a.ts", () => ({ base: "old\n", text: "mine\n" }))).toBe("stale");
  });

  it("readChange: a disk equal to the edits is not stale", async () => {
    app = createDouble({ answers: { "read /p/a.ts": "mine\r\n" } }).install();
    expect(await readChange("/p/a.ts", () => ({ base: "old\r\n", text: "mine\n" }))).toEqual({ ok: true, text: "mine\r\n" });
  });

  it("readChange: under edits a file that is gone asks, one that could not be read does not", async () => {
    const edits = () => ({ base: "old\n", text: "mine\n" });
    app = createDouble({ answers: { "read /p/a.ts": fail("os error 2: no such file") } }).install();
    expect(await readChange("/p/a.ts", edits)).toBe("stale");
    app.answers["read /p/a.ts"] = fail("not connected");
    expect(await readChange("/p/a.ts", edits)).toBe("same");
  });

  it("checkDisk: the same text writes, another asks with what is there, a deleted file asks, a failed read refuses", async () => {
    app = createDouble({ answers: { "read /p/a.ts": "old\n" } }).install();
    const check = () => checkDisk("/p/a.ts", "old\n", "mine\n");
    expect(await check()).toEqual({ do: "write" });
    app.answers["read /p/a.ts"] = "theirs\n";
    expect(await check()).toEqual({ do: "ask", there: "theirs\n" });
    app.answers["read /p/a.ts"] = fail("gone", "missing");
    expect(await check()).toEqual({ do: "ask" });
    app.answers["read /p/a.ts"] = fail("not connected");
    expect(await check()).toMatchObject({ do: "refuse", why: "not connected", fix: expect.stringContaining("ctrl+s") });
    // No copy of it could be kept, so it is not written over either.
    for (const there of ["\0\0", fail("`a.ts` is 5000000 bytes, more than a view reads (4 MiB)")]) {
      app.answers["read /p/a.ts"] = there;
      expect(await check()).toEqual({ do: "refuse", why: "a.ts on disk is no longer text Files can keep a copy of.", fix: "Move that file aside, then save again." });
    }
  });

  it("checkDisk: a disk that already holds the text is saved", async () => {
    app = createDouble({ answers: { "read /p/a.ts": "mine\n" } }).install();
    expect(await checkDisk("/p/a.ts", "old\n", "mine\n")).toEqual({ do: "saved" });
  });

  it("takes the change its own save makes for no change", async () => {
    app = createDouble({ answers: { "read /p/a.ts": "mine\r\n" } }).install();
    // The watch fires while the save is in flight, and again after it.
    expect(await readChange("/p/a.ts", () => ({ base: "old\r\n", text: "mine\n", writing: "mine\r\n" }))).toBe("same");
    expect(await readChange("/p/a.ts", () => ({ base: "mine\r\n", text: "mine\nmore" }))).toBe("base");
  });

  /** The `openItem` asks the view made, as `[kind, item, once]`. */
  const opened = () =>
    app!.calls.filter((c) => c.fn === "tabsAsk" && c.args[0] === "openItem").map((c) => {
      const a = c.args[1] as { kind: string; item: { id: string; title: string; icon?: string; props: { root: string; [k: string]: unknown } }; once?: string };
      return [a.kind, a.item, a.once] as const;
    });

  it("opens a file another view sends with open-file as an item of the tab's Files pane, in the agent's folder by default", async () => {
    app = createDouble().install();
    const stop = serveOpenFile(() => "/p");
    expect(await app.runCommand(OPEN_FILE, ["/p/src/a.ts"])).toBe(true);
    expect(await app.runCommand(OPEN_FILE, ["/q/b.ts", "/q"])).toBe(true);
    // The path is the item's id, the name its title; no icon: the app draws the file's.
    expect(opened()).toEqual([
      [EDITOR, { id: "/p/src/a.ts", title: "a.ts", props: { path: "/p/src/a.ts", root: "/p", at: expect.any(Number) } }, "tab"],
      [EDITOR, { id: "/q/b.ts", title: "b.ts", props: { path: "/q/b.ts", root: "/q", at: expect.any(Number) } }, "tab"],
    ]);
    expect(app.calls.some((c) => c.fn === "openTab" || c.fn === "setShared")).toBe(false);
    // A line from Search puts the caret there.
    await app.runCommand(OPEN_FILE, ["/q/b.ts", "/q", "12"]);
    expect(opened().at(-1)?.[1]).toMatchObject({ id: "/q/b.ts", props: { path: "/q/b.ts", line: 12 } });
    stop();
    expect(await app.runCommand(OPEN_FILE, ["/p/a.ts"])).toBe(false);
  });

  it("openInPane shows the tab that holds the file under another spelling", async () => {
    const pane = (id: string, tab: string, path: string) => ({ id, tab, kind: EDITOR, title: "Files", items: [{ id: path, title: "a.ts" }], focused: false });
    const tab = (id: string, active: boolean) => ({ id, title: id, layout: "one" as const, panes: [], active });
    app = createDouble({
      state: { desk: { folders: [], tabs: [tab("t1", true), tab("t2", false)], panes: [pane("p2", "t2", "c:/p/A.ts"), pane("p1", "t1", "C:\\p\\a.ts")], sessions: [], folder: null, tab: "t1" } },
    }).install();
    await openInPane("c:/P/a.ts", "c:/P", 3);
    expect(opened().at(-1)?.[1]).toMatchObject({ id: "C:\\p\\a.ts", props: { path: "C:\\p\\a.ts", root: "c:/P", line: 3 } });
    // One it does not hold keeps the spelling it was asked with.
    await openInPane("c:/P/b.ts", "c:/P");
    expect(opened().at(-1)?.[1]).toMatchObject({ id: "c:/P/b.ts", props: { path: "c:/P/b.ts" } });
  });

  it("opens a file sent without its root (a restored tab) in the folder of the session that holds it", async () => {
    app = createDouble({ state: { agents: [session("a", "C:\\w\\fr"), session("b", "C:/w")] } }).install();
    const stop = serveOpenFile(() => undefined);
    await app.runCommand(OPEN_FILE, ["c:/w/fr/docs/readme.md"]);
    await app.runCommand(OPEN_FILE, ["C:\\w\\fr\\docs\\readme.md", "D:\\elsewhere"]);
    await app.runCommand(OPEN_FILE, ["D:\\x\\b.md"]);
    expect(opened().map(([, item]) => item.props.root)).toEqual(["C:\\w\\fr", "C:\\w\\fr", "D:\\x"]);
    stop();
  });

  it("says what went wrong when the app refuses the pane, and asks an app without panes to be updated", async () => {
    app = createDouble({ answers: { [`openItem ${EDITOR}`]: refuse("files may not open files:editor", "declare [pane.editor]") } }).install();
    await openInPane("/p/a.ts", "/p");
    expect(app.notices).toEqual(["files may not open files:editor: declare [pane.editor]"]);
    // An app from before the tabs API: its bridge has no `tabsAsk`.
    (app.bridge as { tabsAsk?: unknown }).tabsAsk = undefined;
    await openInPane("/p/a.ts", "/p");
    expect(app.notices.at(-1)).toBe(OLD_APP);
  });

  it("reads an item back as the file it shows: its props, else its id (an item restored from [[tabs]])", () => {
    expect(openOf({ id: "/p/a.ts", props: { path: "/p/a.ts", root: "/p", line: 3, at: 9 } })).toEqual({ path: "/p/a.ts", root: "/p", line: 3, at: 9 });
    expect(openOf({ id: "C:/x/retry.ts" })).toEqual({ path: "C:/x/retry.ts", root: "" });
  });
});

const session = (id: string, cwd: string, state: Agent["state"] = "running"): Agent => ({ id, name: id, command: "", args: [], cwd, machine: "local", state });

describe("ownerOf and sessionAt", () => {
  const all = [session("outer", "C:\\w"), session("inner", "c:/w/fr"), session("gone", "C:/w/fr/docs", "exited"), session("p", "/p")];
  it("picks the deepest running session's folder that holds the path, either slash and drive case", () => {
    expect(ownerOf("C:/w/fr/docs/readme.md", all)?.id).toBe("inner");
    expect(ownerOf("c:\\W-not\\a.md", all)).toBeUndefined();
    expect(ownerOf("C:\\w\\top.md", all)?.id).toBe("outer");
    expect(ownerOf("/p/src/a.ts", all)?.id).toBe("p");
    expect(ownerOf("/q/a.ts", all)).toBeUndefined();
    expect(ownerOf("C:/w", all)).toBeUndefined();
    expect(ownerOf("/p/a.ts", [])).toBeUndefined();
  });
  it("sends a comment to the session running in the root, even when another is focused", () => {
    expect(sessionAt("c:/w/fr", "C:\\w\\fr\\a.md", all, all[0])).toBe("inner");
    expect(sessionAt("c:/w/fr", "C:\\w\\fr\\a.md", all, all[1])).toBe("inner");
    expect(sessionAt("c:/w/fr", "C:\\w\\fr\\a.md", all)).toBe("inner");
    expect(sessionAt("C:/w/fr/docs", "C:/w/fr/docs/a.md", all)).toBeUndefined();
    expect(sessionAt("D:/x", "D:/x/a.md", all)).toBeUndefined();
    expect(sessionAt("/p", "/q/a.md", all, all[3])).toBeUndefined();
  });
});

describe("toDisk and isModified", () => {
  it("keeps LF files LF, writes CRLF files back with CRLF, and keeps a final newline", () => {
    expect(toDisk("a\nb", "a\nb")).toBe("a\nb");
    expect(toDisk("a\nb", "x\r\ny\r\n")).toBe("a\r\nb\r\n");
    expect(toDisk("a\r\nb\n", "x\n")).toBe("a\nb\n");
    expect(toDisk("a", "")).toBe("a");
  });

  it("is modified only when saving would change the file", () => {
    expect(isModified("a\r\nb\r\n", "a\r\nb\r\n")).toBe(false);
    expect(isModified("a\nb\n", "a\r\nb\r\n")).toBe(false); // the Editor's \n of a CRLF file
    expect(isModified("a\nb", "a\nb\n")).toBe(false); // the final newline comes back on save
    expect(isModified("a\nb\nc", "a\r\nb\r\n")).toBe(true);
  });
});

describe("a file's changes since the last commit", () => {
  let app: Double;
  afterEach(() => app?.uninstall());
  const show = "exec git --no-optional-locks show HEAD:./a.ts";
  const status = "exec git --no-optional-locks status --porcelain=v1 -- ./a.ts";

  it("reads the committed text in the file's folder, with \\n line ends", async () => {
    app = createDouble({ answers: { [show]: execOk("a\r\nb\r\n") } }).install();
    expect(await loadCommitted("/p/src/a.ts")).toBe("a\nb\n");
    expect(app.calls[0]).toEqual({ fn: "exec", args: ["git", ["--no-optional-locks", "show", "HEAD:./a.ts"], { cwd: "/p/src" }] });
  });

  it("has nothing to compare with for a new file, outside a repository, when git is refused, or for a binary file", async () => {
    app = createDouble({ answers: { [show]: execOk("", 128, "fatal: path 'a.ts' exists on disk, but not in 'HEAD'") } }).install();
    expect(await loadCommitted("/p/a.ts")).toBeUndefined();
    app.answers[show] = refuse("`files` may not run `git`", 'add "git" to [requires] spawn');
    expect(await loadCommitted("/p/a.ts")).toBeUndefined();
    app.answers[show] = execOk("\x89PNG\0\0");
    expect(await loadCommitted("/p/a.ts")).toBeUndefined();
  });

  it("knows a deleted file from git's status, in the folder or in the index", async () => {
    app = createDouble({ answers: { [status]: execOk(" D a.ts\n") } }).install();
    expect(await isDeleted("/p/a.ts")).toBe(true);
    app.answers[status] = execOk("D  a.ts\n");
    expect(await isDeleted("/p/a.ts")).toBe(true);
    app.answers[status] = execOk(" M a.ts\n");
    expect(await isDeleted("/p/a.ts")).toBe(false);
    app.answers[status] = execOk("", 128, "fatal: not a git repository");
    expect(await isDeleted("/p/a.ts")).toBe(false);
  });

  it("finds where each change starts, from the hunks of git diff -U0", async () => {
    const diff = "diff --git a/a.ts b/a.ts\n--- a/a.ts\n+++ b/a.ts\n@@ -1,0 +2 @@\n+import x\n@@ -4,2 +5,2 @@ export function total\n-a\n-b\n+c\n+d\n@@ -23 +23,0 @@\n-gone\n";
    // Line 2 added (index 1); lines 5 and 6 replaced (index 4); a line removed after line 23 (index 23).
    expect(changedLines(diff)).toEqual([1, 4, 23]);
    expect(changedLines("")).toEqual([]);
    app = createDouble({ answers: { "exec git --no-optional-locks diff -U0 --no-color HEAD -- ./a.ts": execOk(diff) } }).install();
    // One added, two replaced by two, one removed.
    expect(await loadChangedLines("/p/a.ts")).toEqual({ at: [1, 4, 23], count: 6 });
    app.answers["exec git --no-optional-locks diff -U0 --no-color HEAD -- ./a.ts"] = { ...execOk(diff), truncated: true };
    expect(await loadChangedLines("/p/a.ts")).toEqual({ at: [1, 4, 23] });
    expect(changedCount("")).toBe(0);
    app.answers["exec git --no-optional-locks diff -U0 --no-color HEAD -- ./a.ts"] = execOk("", 128, "fatal: bad revision 'HEAD'");
    expect(await loadChangedLines("/p/a.ts")).toEqual({ at: [] });
  });

  it("knows a comparison that would hold the view: too many lines changed in too many", () => {
    const long = (n: number, line = "}") => `${line}\n`.repeat(n);
    const file = long(130_000);
    // Two far edits are two lines; git's count wins, when there is one.
    const far = `x\n${long(129_998)}x\n`;
    expect(tooMany(file, far)).toBe(false);
    expect(tooMany(file, far, 4000)).toBe(true);
    // Pretty JSON: the same short lines over and over, some of them changed all through it.
    const spread = `${long(50)}x\n`.repeat(2549);
    expect(tooMany(file, spread)).toBe(true);
    expect(tooMany(file, spread, 4)).toBe(false);
    // A change in one place is quick, whatever git counted; so are a new file and a small one.
    expect(tooMany(file, `${long(60_000)}x\n${long(69_999)}`, 200_000)).toBe(false);
    expect(tooMany("", file)).toBe(false);
    expect(tooMany(long(5000), long(5000, "x"))).toBe(false);
  });

  it("counts the lines two texts differ by, moved ones too", () => {
    expect(apart("a\n", "a\n")).toBe(0);
    expect(apart("a\nb\nc\n", "a\nx\nc\n")).toBe(2);
    expect(apart("1\nx\nx\n2\n", "3\nx\nx\nx\n4\n")).toBe(5);
    // One line moved to the end, and all of them turned around: one of these stays.
    expect(apart("1\n2\n3\n4\n", "2\n3\n4\n1\n")).toBe(2);
    expect(apart("1\n2\n3\n4", "4\n3\n2\n1")).toBe(6);
  });

  it("goes to the next change down or up, around the ends", () => {
    expect(nextChange([1, 4, 23], 0, 1)).toBe(1);
    expect(nextChange([1, 4, 23], 4, 1)).toBe(23);
    expect(nextChange([1, 4, 23], 23, 1)).toBe(1);
    expect(nextChange([1, 4, 23], 4, -1)).toBe(1);
    expect(nextChange([1, 4, 23], 0, -1)).toBe(23);
    expect(nextChange([], 0, 1)).toBeUndefined();
  });
});

describe("the find and go-to-line rows", () => {
  it("says which match the caret is on, how many there are, or why there is none", () => {
    expect(foundText("round", { count: 6, current: 2 })).toEqual({ text: "3 of 6", bad: false });
    expect(foundText("round", { count: 6, current: null })).toEqual({ text: "6 matches", bad: false });
    expect(foundText("round", { count: 1 })).toEqual({ text: "1 match", bad: false });
    expect(foundText("rounnd", { count: 0 })).toEqual({ text: "no results", bad: true });
    expect(foundText("", { count: 0 })).toEqual({ text: "", bad: false });
    expect(foundText("(", { count: 0, error: "unclosed group" })).toEqual({ text: "not a regular expression: unclosed group", bad: true });
    expect(foundText("e", { count: 10000, current: 0 })).toEqual({ text: "1 of 10 000+", bad: false });
  });

  it("takes a line number inside the file, and says why another is none", () => {
    expect(lineAt("23", 29)).toEqual({ line: 22 });
    expect(lineAt(" 1 ", 29)).toEqual({ line: 0 });
    expect(lineAt("400", 29)).toEqual({ why: "the file has 29 lines" });
    expect(lineAt("2", 1)).toEqual({ why: "the file has 1 line" });
    for (const typed of ["", "0", "-3", "1.5", "abc"]) expect(lineAt(typed, 29)).toEqual({ why: "type a line number" });
  });

  it("tells a file with a line too long for the syntax colours", () => {
    const at = "x".repeat(LONG_LINE);
    expect(hasLongLine("")).toBe(false);
    expect(hasLongLine(`a\n${at}\nb\n`)).toBe(false);
    expect(hasLongLine(`a\n${at}x\nb`)).toBe(true);
    expect(hasLongLine(`${at}x`)).toBe(true);
    expect(hasLongLine(`a\n${at}x`)).toBe(true);
  });

  it("keeps the editor's colours for a line too long for the diff's", () => {
    expect([LONG_DIFF_LINE, LONG_LINE]).toEqual([2_000, 10_000]);
    const line = "x".repeat(LONG_DIFF_LINE);
    expect(hasLongLine(`a\n${line}`, LONG_DIFF_LINE)).toBe(false);
    expect(hasLongLine(`a\n${line}x`, LONG_DIFF_LINE)).toBe(true);
    expect(hasLongLine(`a\n${line}x`)).toBe(false);
  });
});

describe("problem", () => {
  it("says a file is gone by the node's code `missing`, by its words only from a node with no code", () => {
    expect(problem({ ok: false, error: "could not read: gone", code: "missing" }).fix).toContain("no longer there");
    expect(problem({ ok: false, error: "os error 2", code: "too_large" }).fix).not.toContain("no longer there");
    expect(problem({ ok: false, error: "The system cannot find the file specified. (os error 2)" }).fix).toContain("no longer there");
  });
});
