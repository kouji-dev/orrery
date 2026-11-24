import { afterEach, describe, expect, it } from "vitest";
import { createDouble, execOk, fail, refuse, type Double } from "@getorrery/app/testing";
import {
  gitPath,
  hasChanges,
  isDir,
  isModified,
  join,
  loadDir,
  loadFile,
  loadStatus,
  NO_STATUS,
  OPEN_FILE,
  parentOf,
  parsePorcelain,
  readChange,
  relative,
  markOf,
  saveText,
  serialByKey,
  serveOpenFile,
  sortEntries,
  statusOf,
  toDisk,
  toItems,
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
        "exec git --no-optional-locks status --porcelain=v1 -z": execOk(" M sub/a.ts\0"),
      },
    }).install();
    expect([...(await loadStatus("/r/sub")).files]).toEqual([["a.ts", "M"]]);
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

  it("takes the change its own save makes for no change", async () => {
    app = createDouble({ answers: { "read /p/a.ts": "mine\r\n" } }).install();
    // The watch fires while the save is in flight, and again after it.
    expect(await readChange("/p/a.ts", () => ({ base: "old\r\n", text: "mine\n", writing: "mine\r\n" }))).toBe("same");
    expect(await readChange("/p/a.ts", () => ({ base: "mine\r\n", text: "mine\nmore" }))).toBe("same");
  });

  it("opens a file another view sends with open-file, in the agent's folder by default", async () => {
    app = createDouble().install();
    const stop = serveOpenFile(() => "/p");
    expect(await app.runCommand(OPEN_FILE, ["/p/src/a.ts"])).toBe(true);
    expect(await app.runCommand(OPEN_FILE, ["/q/b.ts", "/q"])).toBe(true);
    expect(app.calls.filter((c) => c.fn === "setShared" || c.fn === "openTab").map((c) => c.args)).toEqual([
      ["open", { path: "/p/src/a.ts", root: "/p" }],
      ["file", { title: "a.ts" }],
      ["open", { path: "/q/b.ts", root: "/q" }],
      ["file", { title: "b.ts" }],
    ]);
    stop();
    expect(await app.runCommand(OPEN_FILE, ["/p/a.ts"])).toBe(false);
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
