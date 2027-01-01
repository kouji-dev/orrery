import { afterEach, describe, expect, it } from "vitest";
import { createDouble, execOk, fail, refuse, type Double } from "@getorrery/app/testing";
import {
  age,
  asVersion,
  committed,
  gitFailure,
  groupAt,
  historyDir,
  loadAt,
  loadBlame,
  loadLog,
  loadSnaps,
  LOCAL_CAP,
  LOCAL_MAX,
  parseBlame,
  parseLog,
  parseSnaps,
  pathHash,
  readSnap,
  size,
  snapshot,
  toPrune,
  utf8,
  writeOver,
} from "../views/history";

const A = "a".repeat(40);
const B = "b".repeat(40);
const ZERO = "0".repeat(40);
const ROOT = "/p/shop";
const FILE = "/p/shop/src/a.ts";
const DIR = historyDir(ROOT, FILE);

let app: Double | undefined;
afterEach(() => app?.uninstall());
const install = (answers: Record<string, unknown> = {}) => (app = createDouble({ answers }).install());

const BLAME = [
  `${A} 1 1 2`,
  "author Ann Lee",
  "author-mail <ann@example.com>",
  "author-time 1700000000",
  "summary First words",
  "filename src/a.ts",
  "\tline one",
  `${A} 2 2`,
  "\tline two",
  `${ZERO} 3 3 1`,
  "author Not Committed Yet",
  "author-time 1700000500",
  "summary Version of src/a.ts from src/a.ts",
  "filename src/a.ts",
  "\tline three",
  `${B} 1 4 1`,
  "author Bo",
  "author-time 1690000000",
  "summary Older\twith a tab",
  "filename src/old.ts",
  "\tline four",
  `${A} 3 5 1`,
  "\tline five",
  "",
].join("\n");

describe("blame", () => {
  it("groups the lines one commit changed in a row, with its details", () => {
    const g = parseBlame(BLAME);
    expect(g.map((x) => [x.sha[0], x.from, x.to])).toEqual([["a", 1, 2], ["0", 3, 3], ["b", 4, 4], ["a", 5, 5]]);
    expect(g[0]).toMatchObject({ author: "Ann Lee", time: 1700000000, summary: "First words" });
    expect(g[3].author).toBe("Ann Lee");
    expect(committed(g[1])).toBe(false);
    expect(committed(g[2])).toBe(true);
    expect(groupAt(g, 2)?.from).toBe(1);
    expect(groupAt(g, 9)).toBeUndefined();
    expect(parseBlame("")).toEqual([]);
  });

  it("reads the saved file read only, from its folder", async () => {
    const d = install({ "exec git --no-optional-locks blame --porcelain -- ./a.ts": execOk(BLAME) });
    const r = await loadBlame(FILE);
    expect(r.ok && r.value.length).toBe(4);
    expect(d.calls[0].args[2]).toEqual({ cwd: "/p/shop/src" });
  });

  it("says a folder with no repository, a file git does not hold, and git missing, each with its fix", async () => {
    const key = "exec git --no-optional-locks blame --porcelain -- ./a.ts";
    install({ [key]: execOk("", 128, "fatal: not a git repository (or any of the parent directories): .git") });
    expect(await loadBlame(FILE)).toMatchObject({ ok: false, kind: "repo", fix: expect.stringContaining("git init") });
    install({ [key]: execOk("", 128, "fatal: no such path 'src/a.ts' in HEAD") });
    expect(await loadBlame(FILE)).toMatchObject({ ok: false, kind: "tracked", why: "a.ts is not in git yet." });
    install({ [key]: fail("program not found") });
    expect(await loadBlame(FILE)).toMatchObject({ ok: false, kind: "error", fix: expect.stringContaining("git is installed") });
    install({ [key]: refuse("spawn git is not declared", "add it to [requires]") });
    expect(await loadBlame(FILE)).toMatchObject({ ok: false, kind: "error", why: "spawn git is not declared" });
    expect(gitFailure({ ok: true, value: execOk("", 1, "") }, FILE).why).toBe("git stopped with code 1.");
  });

  it("says ages as people do", () => {
    const now = 1700000000 * 1000;
    expect(age(1700000000 - 10, now)).toBe("now");
    expect(age(1700000000 - 300, now)).toBe("5m");
    expect(age(1700000000 - 3 * 3600, now)).toBe("3h");
    expect(age(1700000000 - 2 * 86400, now)).toBe("2d");
    expect(age(1700000000 - 65 * 86400, now)).toBe("2mo");
    expect(age(1700000000 - 800 * 86400, now)).toBe("2y");
  });
});

describe("file history", () => {
  const LOG_KEY = "exec git --no-optional-locks log --follow -n 200 --name-only --format=%x1e%H%x1f%an%x1f%at%x1f%s -- ./a.ts";
  const LOG = `\x1e${A}\x1fAnn\x1f1700000000\x1fRename it\n\nsrc/a.ts\n\x1e${B}\x1fBo\x1f1690000000\x1fFirst\x1fwith a unit separator\n\nsrc/old.ts\n`;

  it("lists the commits newest first, with the path each had", () => {
    expect(parseLog(LOG)).toEqual([
      { sha: A, author: "Ann", time: 1700000000, subject: "Rename it", path: "src/a.ts" },
      { sha: B, author: "Bo", time: 1690000000, subject: "First\x1fwith a unit separator", path: "src/old.ts" },
    ]);
    expect(parseLog("")).toEqual([]);
  });

  it("reads the log through renames, and says a file no commit holds", async () => {
    install({ [LOG_KEY]: execOk(LOG) });
    const r = await loadLog(FILE);
    expect(r.ok && r.value.map((c) => c.path)).toEqual(["src/a.ts", "src/old.ts"]);
    install({ [LOG_KEY]: execOk("") });
    expect(await loadLog(FILE)).toMatchObject({ ok: false, kind: "tracked" });
  });

  it("shows the file as a commit left it: its old path, `\\n` line ends; binary and over 2 MB are named", async () => {
    install({ [`exec git --no-optional-locks show ${B}:src/old.ts`]: execOk("one\r\ntwo\r\n") });
    expect(await loadAt(FILE, { sha: B, author: "Bo", time: 0, subject: "", path: "src/old.ts" })).toEqual({ ok: true, text: "one\ntwo\n" });
    expect(asVersion("a\0b")).toMatchObject({ ok: false, why: "This version is binary." });
    expect(asVersion("x".repeat(2 * 1024 * 1024 + 1))).toMatchObject({ ok: false, why: "This version is over 2 MB." });
  });
});

describe("local history", () => {
  it("keeps each file's copies in a folder named after its path inside the agent's folder", () => {
    expect(DIR).toBe(`/p/shop/.orrery/history/${pathHash("src/a.ts")}`);
    expect(historyDir("C:\\p\\shop", "C:\\p\\shop\\src\\a.ts")).toBe(`C:\\p\\shop\\.orrery\\history\\${pathHash("src/a.ts")}`);
    expect(pathHash("src/a.ts")).toMatch(/^[0-9a-f]{16}$/);
    expect(pathHash("src/a.ts")).not.toBe(pathHash("src/b.ts"));
  });

  it("counts UTF-8 bytes", () => {
    expect(utf8("abc")).toBe(3);
    expect(utf8("é")).toBe(2);
    expect(utf8("→")).toBe(3);
    expect(utf8("😀")).toBe(4);
  });

  it("lists the copies newest first and drops what is past 30 or 5 MB together", () => {
    const snaps = parseSnaps([
      { name: "100-10.txt", kind: "file" },
      { name: "300-10.txt", kind: "file" },
      { name: "notes.md", kind: "file" },
      { name: "200-10.txt", kind: "dir" },
    ]);
    expect(snaps.map((s) => s.at)).toEqual([300, 100]);
    const many = Array.from({ length: LOCAL_MAX + 2 }, (_, i) => ({ name: `${i}-1.txt`, at: 1000 - i, bytes: 1 }));
    expect(toPrune(many).map((s) => s.at)).toEqual([1000 - LOCAL_MAX, 1000 - LOCAL_MAX - 1]);
    const big = [LOCAL_CAP - 10, 2, 3, 6].map((bytes, i) => ({ name: `${i}-x`, at: 4 - i, bytes }));
    expect(toPrune(big).map((s) => s.at)).toEqual([1]);
  });

  it("the three newest copies are never pruned: a restore makes three at once", () => {
    const full = [4, 3, 2, 1].map((at) => ({ name: `${at}-x`, at, bytes: LOCAL_CAP }));
    expect(toPrune(full).map((s) => s.at)).toEqual([1]);
  });

  it("writes a copy at a save, then deletes the oldest past the limits", async () => {
    const d = install({
      [`list ${DIR}`]: Array.from({ length: LOCAL_MAX + 1 }, (_, i) => ({ name: `${i + 1}-3.txt`, kind: "file" })),
    });
    expect(await snapshot(ROOT, FILE, "new", 99)).toEqual({ ok: true });
    expect(d.writes).toEqual([{ path: `${DIR}/99-3.txt`, text: "new" }]);
    const removed = d.calls.filter((c) => c.fn === "run").map((c) => c.args);
    expect(removed).toEqual([["fs.remove", [`${DIR}/1-3.txt`]]]);
  });

  it("makes its folders on the first copy, one by one, and tells git to leave them out", async () => {
    let tries = 0;
    const d = install({ [`list ${DIR}`]: [] });
    // The first write fails (no folder yet), the next one works.
    Object.defineProperty(d.answers, `write ${DIR}/105-1.txt`, { enumerable: true, configurable: true, get: () => (tries++ ? null : fail("os error 3")) });
    expect(await snapshot(ROOT, FILE, "x", 105)).toEqual({ ok: true });
    expect(d.calls.filter((c) => c.fn === "run").map((c) => c.args[1])).toEqual([["/p/shop/.orrery"], ["/p/shop/.orrery/history"], [DIR]]);
    expect(d.writes).toContainEqual({ path: "/p/shop/.orrery/history/.gitignore", text: "*\n" });
  });

  it("says why a copy could not be kept, and keeps none of a file outside the folder or over the cap", async () => {
    install({ [`write ${DIR}/106-1.txt`]: refuse("write is not declared", "add it to [requires]") });
    expect(await snapshot(ROOT, FILE, "x", 106)).toMatchObject({ ok: false, why: "write is not declared" });
    const d = install();
    expect(await snapshot(ROOT, "/elsewhere/a.ts", "x", 5)).toMatchObject({ ok: false, why: expect.stringContaining("inside the session's folder") });
    expect(await snapshot(ROOT, FILE, "x".repeat(LOCAL_CAP + 1), 5)).toEqual({ ok: true });
    expect(d.writes).toEqual([]);
  });

  it("two copies of one size in one millisecond are two files", async () => {
    const d = install({ [`list ${DIR}`]: [] });
    const now = Date.now();
    await snapshot(ROOT, FILE, "one", now);
    await snapshot(ROOT, FILE, "two", now);
    expect(d.writes).toEqual([
      { path: `${DIR}/${now}-3.txt`, text: "one" },
      { path: `${DIR}/${now + 1}-3.txt`, text: "two" },
    ]);
  });

  it("writeOver: a copy of what the file held, then the text; nothing over another text, a missing or a large one, or with no copy", async () => {
    const wrote = () => d.writes.map((w) => [w.path === FILE ? "file" : "copy", w.text]);
    let d = install({ [`read ${FILE}`]: "old", [`list ${DIR}`]: [] });
    expect(await writeOver(ROOT, FILE, "old", "new")).toEqual({ ok: true });
    expect(wrote()).toEqual([["copy", "old"], ["file", "new"], ["copy", "new"]]);

    d = install({ [`read ${FILE}`]: "the agent's" });
    expect(await writeOver(ROOT, FILE, "old", "new")).toMatchObject({ ok: false, why: "It changed on disk since it was read." });
    d.answers[`read ${FILE}`] = fail("No such file", "missing");
    expect(await writeOver(ROOT, FILE, "old", "new")).toMatchObject({ ok: false, why: "It is gone from the disk." });
    expect(await writeOver(ROOT, FILE, "x".repeat(2 * 1024 * 1024 + 1), "new")).toMatchObject({ ok: false, why: expect.stringContaining("over 2 MB") });
    d.answers[`read ${FILE}`] = "new";
    expect(await writeOver(ROOT, FILE, "old", "new")).toEqual({ ok: true });
    expect(d.writes).toEqual([]);

    // An agent writes while the copy is made: its text stays.
    d = install({ [`read ${FILE}`]: "old", [`list ${DIR}`]: [] });
    const write = d.bridge.writeTextFile;
    d.bridge.writeTextFile = (p, text) => ((d.answers[`read ${FILE}`] = "the agent's"), write(p, text));
    expect(await writeOver(ROOT, FILE, "old", "new")).toMatchObject({ ok: false, why: "It changed on disk since it was read." });
    expect(wrote()).toEqual([["copy", "old"]]);

    // No copy, no write: another root's folder keeps none of this file.
    d = install({ [`read ${FILE}`]: "old" });
    expect(await writeOver("/p/api", FILE, "old", "new")).toMatchObject({ ok: false, why: expect.stringContaining("local history first") });
    expect(d.writes).toEqual([]);
  });

  it("lists none before the first copy, says a refusal, and reads a copy", async () => {
    install({ [`list ${DIR}`]: fail("os error 3: the system cannot find the path") });
    expect(await loadSnaps(ROOT, FILE)).toEqual({ ok: true, value: [] });
    install({ [`list ${DIR}`]: refuse("read is not declared", "add it to [requires]") });
    expect(await loadSnaps(ROOT, FILE)).toMatchObject({ ok: false, why: "read is not declared" });
    install({ [`read ${DIR}/7-2.txt`]: "a\r\n" });
    expect(await readSnap(ROOT, FILE, { name: "7-2.txt", at: 7, bytes: 2 })).toEqual({ ok: true, text: "a\n" });
  });

  it("says a size as people read it", () => {
    expect(size(812)).toBe("812 B");
    expect(size(14 * 1024)).toBe("14 KB");
    expect(size(1.2 * 1024 * 1024)).toBe("1.2 MB");
  });
});
