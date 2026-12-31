import { afterEach, describe, expect, it, vi } from "vitest";
import { createDouble, execOk, fail, refuse, type Double } from "@getorrery/app/testing";
import {
  DIFF_ARGS,
  flatten,
  formatReview,
  hunkPatch,
  loadDiff,
  parsePatch,
  sendReview,
  setComment,
  UNTRACKED_ARGS,
  where,
  filePatch,
  parseNumstat,
  commentCounts,
  loadList,
  patchCache,
  patchArgs,
  LIST_ARGS,
  lineOfComment,
  lineInFile,
  lineInPatch,
  undrawable,
  lineText,
  setLineComment,
  moved,
  putAgent,
  dropSent,
  queuedCount,
  readQueue,
  saveQueue,
  keepQueue,
  restoreQueue,
  sendQueue,
  serveDiscard,
  serveComment,
  addPlaceComment,
  commentProblem,
  PER_MESSAGE,
  QUEUE,
  discardQuestion,
  loadCommented,
  nextItem,
  openInFiles,
  WORKTREE_WATCH,
  loadNewPatch,
  NEW_MAX,
  newFileArgs,
  QUEUED,
  type Comment,
  type Queue,
  threads,
} from "../views/review";

// The queue is Review's own only in an app before decision 0217: this file is that app, with no `threads`
// (test/threads.test.ts is the app that has them).
vi.mock("@getorrery/app", async (real) => {
  const { threads: _, ...older } = await real<typeof import("@getorrery/app")>();
  return { ...older, threads: undefined };
});

it("loads in an app with no threads, and keeps its queue there", () => {
  expect(threads).toBeUndefined();
  const app = createDouble().install();
  saveQueue(putAgent({}, { id: "t1", name: "docs", cwd: "/p", machine: "local" }, [{ path: "a.ts", header: "L:new:0", where: "line 1", text: "why" }], ""));
  expect(readQueue().t1.comments.map((c) => c.text)).toEqual(["why"]);
  app.uninstall();
});

// Captured from git 2.x: an edit with two hunks, a rename with an edit, a deleted file, a new file whose name has a
// space (git ends its +++ line with a tab), and a binary.
const PATCH = [
  "diff --git a/src/a.ts b/src/a.ts",
  "index 1111111..2222222 100644",
  "--- a/src/a.ts",
  "+++ b/src/a.ts",
  "@@ -1,3 +1,4 @@",
  " one",
  "+two",
  " three",
  " four",
  "@@ -10 +11,0 @@ fn tail",
  "-gone",
  "diff --git a/old.ts b/new.ts",
  "similarity index 90%",
  "rename from old.ts",
  "rename to new.ts",
  "--- a/old.ts",
  "+++ b/new.ts",
  "@@ -5 +5 @@",
  "-x",
  "+y",
  "diff --git a/del.ts b/del.ts",
  "deleted file mode 100644",
  "--- a/del.ts",
  "+++ /dev/null",
  "@@ -1,2 +0,0 @@",
  "-a",
  "-b",
  "diff --git a/sp ace.txt b/sp ace.txt",
  "new file mode 100644",
  "--- /dev/null",
  "+++ b/sp ace.txt\t",
  "@@ -0,0 +1 @@",
  "+hi",
  "\\ No newline at end of file",
  "diff --git a/i.png b/i.png",
  "Binary files a/i.png and b/i.png differ",
  "",
].join("\n");

describe("parsePatch", () => {
  const files = parsePatch(PATCH);

  it("splits files and hunks, with paths, renames and binaries", () => {
    expect(files.map((f) => [f.path, f.from, f.hunks.length, f.binary])).toEqual([
      ["src/a.ts", undefined, 2, false],
      ["new.ts", "old.ts", 1, false],
      ["del.ts", undefined, 1, false],
      ["sp ace.txt", undefined, 1, false],
      ["i.png", undefined, 0, true],
    ]);
  });

  it("reads each hunk's ranges, a missing count as 1", () => {
    expect(files[0].hunks[1]).toMatchObject({ oldStart: 10, oldLines: 1, newStart: 11, newLines: 0, lines: ["-gone"] });
    expect(files[3].hunks[0]).toMatchObject({ newStart: 1, newLines: 1, lines: ["+hi", "\\ No newline at end of file"] });
  });

  it("says which lines a hunk changes", () => {
    expect(where(files[0].hunks[0])).toBe("lines 1-4");
    expect(where(files[0].hunks[1])).toBe("deleted line 10");
    expect(where(files[2].hunks[0])).toBe("deleted lines 1-2");
    expect(where(files[3].hunks[0])).toBe("line 1");
  });

  it("gives DiffView one hunk under its file's header", () => {
    expect(hunkPatch(files[1], files[1].hunks[0])).toBe(
      "diff --git a/old.ts b/new.ts\nsimilarity index 90%\nrename from old.ts\nrename to new.ts\n--- a/old.ts\n+++ b/new.ts\n@@ -5 +5 @@\n-x\n+y\n",
    );
  });

  it("reads an empty diff as no files, and flattens hunks in order", () => {
    expect(parsePatch("")).toEqual([]);
    expect(flatten(files).map((h) => h.hunk.header)).toEqual([
      "@@ -1,3 +1,4 @@",
      "@@ -10 +11,0 @@ fn tail",
      "@@ -5 +5 @@",
      "@@ -1,2 +0,0 @@",
      "@@ -0,0 +1 @@",
    ]);
  });
});

describe("comments", () => {
  const files = parsePatch(PATCH);
  const [a, b] = files[0].hunks;

  it("keeps one comment per hunk, replaces it, and removes it with empty text", () => {
    let c: Comment[] = setComment([], files[0], a, " name this better ");
    c = setComment(c, files[0], b, "why remove?");
    c = setComment(c, files[0], a, "rename it");
    expect(c.map((x) => x.text)).toEqual(["why remove?", "rename it"]);
    expect(setComment(c, files[0], b, "  ")).toHaveLength(1);
  });

  it("writes them as one message, grouped by file, one line each", () => {
    let c = setComment([], files[0], a, "rename it\nplease");
    c = setComment(c, files[2], files[2].hunks[0], "keep this file");
    c = setComment(c, files[0], b, "why remove?");
    expect(formatReview(c)).toBe(
      [
        "Review of your changes. Please address each comment:",
        "",
        "src/a.ts",
        "- lines 1-4: rename it please",
        "- deleted line 10: why remove?",
        "",
        "del.ts",
        "- deleted lines 1-2: keep this file",
      ].join("\n"),
    );
  });
});

describe("with the double", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const DIFF = `exec git ${DIFF_ARGS.join(" ")}`;
  const UNTRACKED = `exec git ${UNTRACKED_ARGS.join(" ")}`;

  it("reads the diff and the untracked files in the agent's folder", async () => {
    app = createDouble({ answers: { [DIFF]: execOk(PATCH), [UNTRACKED]: execOk("notes.md\nsrc/new.ts\n") } }).install();
    const d = await loadDiff("/p/shop");
    expect(d.ok && [d.files.length, d.untracked]).toEqual([5, ["notes.md", "src/new.ts"]]);
    expect(gitCalls(app)[0].args[2]).toEqual({ cwd: "/p/shop" });
  });

  it("says a repository without a commit has nothing to compare with", async () => {
    app = createDouble({ answers: { [DIFF]: execOk("", 128, "fatal: ambiguous argument 'HEAD': unknown revision") } }).install();
    expect(await loadDiff("/p")).toMatchObject({ ok: false, fix: "Make a first commit, then press r." });
  });

  it("shows the node's refusal as it is", async () => {
    app = createDouble({ answers: { [DIFF]: refuse("`review` may not run `git`", 'add "git" to [requires] spawn') } }).install();
    expect(await loadDiff("/p")).toEqual({ ok: false, why: "`review` may not run `git`", fix: 'add "git" to [requires] spawn' });
  });

  it("sends the review to the agent with agent.send, and writes no file", async () => {
    app = createDouble().install();
    const files = parsePatch(PATCH);
    const c = setComment([], files[0], files[0].hunks[0], "rename it");
    expect(await sendReview("t1", c)).toEqual({ ok: true });
    expect(app.calls).toEqual([{ fn: "run", args: ["agent.send", ["t1", formatReview(c)]] }]);
    expect(app.writes).toEqual([]);
  });

  it("keeps the comments when the send fails, and says so", async () => {
    app = createDouble({ answers: { "run agent.send": fail("no agent t1") } }).install();
    expect(await sendReview("t1", [])).toEqual({
      ok: false,
      why: "The review was not sent: no agent t1",
      fix: "Your comments are kept; send again.",
    });
  });
});

describe("comments on a line", () => {
  const files = parsePatch(PATCH);
  const a = files[0];

  it("reads a line of either side from the hunks", () => {
    // @@ -1,3 +1,4 @@: one / +two / three / four
    expect(lineText(a, "new", 1)).toBe("two");
    expect(lineText(a, "old", 1)).toBe("three");
    expect(lineText(a, "new", 3)).toBe("four");
    expect(lineText(a, "old", 9)).toBe("gone");
    expect(lineText(a, "new", 50)).toBeUndefined();
    expect(lineText(files[3], "new", 0)).toBe("hi");
  });

  it("a line of the file is another one in nsh's count of the patch, from the second hunk on", () => {
    // old: 3 lines of the first hunk, then line 10; new: 4, then none (`+11,0`).
    expect(lineInPatch(a, "new", 1)).toBe(1);
    expect(lineInPatch(a, "old", 9)).toBe(3);
    expect(lineInFile(a, "old", 3)).toBe(9);
    expect(lineInPatch(a, "old", 5)).toBeUndefined();
    expect(lineInPatch(files[1], "new", 4)).toBe(0);
    expect(lineInFile(files[1], "new", 0)).toBe(4);
  });

  it("sets, replaces and removes a line's comment, quoting the line", () => {
    let cs = setLineComment([], a, "new", 1, " why two? ");
    expect(cs).toMatchObject([{ path: "src/a.ts", header: "L:new:1", where: "line 2", text: "why two?", quote: "two" }]);
    cs = setLineComment(cs, a, "new", 1, "again");
    expect(cs.map((c) => c.text)).toEqual(["again"]);
    expect(lineOfComment(cs[0])).toEqual({ side: "new", line: 1 });
    expect(setLineComment(cs, a, "new", 1, "  ")).toEqual([]);
    expect(setLineComment([], a, "old", 9, "keep it")[0].where).toBe("deleted line 10");
  });

  it("is told apart from a hunk's comment", () => {
    const h = setComment([], a, a.hunks[0], "x")[0];
    expect(lineOfComment(h)).toBeUndefined();
  });

  it("writes the overall note after the comments", () => {
    const cs = setLineComment([], a, "new", 1, "why?");
    expect(formatReview(cs, " ship it ")).toBe(
      ["Review of your changes. Please address each comment:", "", "src/a.ts", "- line 2: why?", "  > two", "", "ship it"].join("\n"),
    );
    expect(formatReview(cs)).not.toContain("ship");
  });

  it("cuts a long quote at 200 characters and marks a line that moved", () => {
    const c: Comment = { path: "src/a.ts", header: "L:new:1", where: "line 2", text: "why?", quote: "x".repeat(250) };
    const msg = formatReview([c], "", () => true);
    expect(msg).toContain("- line 2 (the line moved or changed since): why?");
    expect(msg).toContain(`  > ${"x".repeat(199)}…`);
    expect(msg.split("\n").find((l) => l.startsWith("  > "))!.length).toBe(4 + 200);
  });

  it("says a comment moved when its quote is no longer at its line", () => {
    const [c] = setLineComment([], a, "new", 1, "why?");
    expect(moved(c, files)).toBe(false);
    expect(moved(c, parsePatch(PATCH.replace("+two", "+deux")))).toBe(true);
    expect(moved(c, [])).toBe(true);
    expect(moved(setComment([], a, a.hunks[0], "x")[0], [])).toBe(false);
    // One of a Review that took the diff's count for the file's line: no words, and no such line here.
    expect(moved({ path: "src/a.ts", header: "L:old:5", where: "deleted line 6", text: "why?" }, files)).toBe(true);
  });

  it("says why a patch is not drawn: a hunk cut short, too many changes", () => {
    const of = (text: string) => undrawable(parsePatch(`diff --git a/x b/x\n--- a/x\n+++ b/x\n${text}`)[0]);
    expect(files.map(undrawable)).toEqual(files.map(() => undefined));
    expect(of("@@ -1,2 +1,2 @@\n a\n-b\n")).toContain("cannot be read whole");
    expect(of(`@@ -1,20000 +1,10000 @@\n${"-a\n b\n".repeat(10_000)}`)).toBe("x has 10000 changes in 20001 lines: too many to draw.");
    expect(of(`@@ -1,20000 +0,0 @@\n${"-a\n".repeat(20_000)}`)).toBeUndefined();
  });

  it("gives one file's patch", () => {
    expect(filePatch(a)).toBe(PATCH.split("diff --git a/old.ts")[0]);
  });
});

/** The reads, without the question of where the repository's top is (unanswered here: the folder itself). */
const gitCalls = (app: Double) => app.calls.filter((c) => c.fn === "exec" && (c.args[1] as string[])[0] !== "rev-parse");

// `git diff HEAD -M --numstat -z` for the same changes as PATCH.
const NUMSTAT = ["1\t1\tsrc/a.ts", "1\t1\t", "old.ts", "new.ts", "0\t2\tdel.ts", "1\t0\tsp ace.txt", "-\t-\ti.png", ""].join("\0");

describe("the file list from numstat", () => {
  it("reads paths, renames, counts and binaries, with no patch text", () => {
    expect(parseNumstat(NUMSTAT)).toEqual([
      { path: "src/a.ts", added: 1, deleted: 1, binary: false },
      { path: "new.ts", from: "old.ts", added: 1, deleted: 1, binary: false },
      { path: "del.ts", added: 0, deleted: 2, binary: false },
      { path: "sp ace.txt", added: 1, deleted: 0, binary: false },
      { path: "i.png", added: 0, deleted: 0, binary: true },
    ]);
  });

  it("reads an empty range as no files, and a renamed binary", () => {
    expect(parseNumstat("")).toEqual([]);
    expect(parseNumstat("-\t-\t\0a.png\0b.png\0")).toEqual([{ path: "b.png", from: "a.png", added: 0, deleted: 0, binary: true }]);
  });

  it("counts comments per path once", () => {
    const cs: Comment[] = [
      { path: "a.ts", header: "L:new:1", where: "line 2", text: "x" },
      { path: "b.ts", header: "L:new:1", where: "line 2", text: "y" },
      { path: "a.ts", header: "L:new:3", where: "line 4", text: "z" },
    ];
    const m = commentCounts(cs);
    expect([m.get("a.ts"), m.get("b.ts"), m.get("c.ts")]).toEqual([2, 1, undefined]);
    expect(commentCounts([{ path: "a.ts", n: 2 }, { path: "a.ts", n: 1 }]).get("a.ts")).toBe(3);
    expect(commentCounts([]).size).toBe(0);
  });
});

describe("the list and the patches with the double", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const LIST = `exec git ${LIST_ARGS.join(" ")}`;
  const UNTRACKED = `exec git ${UNTRACKED_ARGS.join(" ")}`;
  const files = parseNumstat(NUMSTAT);
  const one = (paths: string[]) => `exec git ${patchArgs(paths).join(" ")}`;
  const aPatch = PATCH.split("diff --git a/old.ts")[0];
  const renamePatch = `diff --git a/old.ts${PATCH.split("diff --git a/old.ts")[1].split("diff --git a/del.ts")[0]}`;

  it("lists the files with numstat only, then the untracked ones as new files", async () => {
    app = createDouble({ answers: { [LIST]: execOk(NUMSTAT), [UNTRACKED]: execOk("notes.md\n") } }).install();
    const l = await loadList("/p/shop");
    expect(l.ok && [l.files.map((f) => f.path), l.untracked]).toEqual([["src/a.ts", "new.ts", "del.ts", "sp ace.txt", "i.png", "notes.md"], []]);
    expect(l.ok && l.files[5]).toEqual({ path: "notes.md", added: 0, deleted: 0, binary: false, isNew: true });
    expect(gitCalls(app).map((c) => (c.args[1] as string[]).includes("--numstat") || (c.args[1] as string[])[0] === "ls-files")).toEqual([true, true]);
  });

  it("says why the list could not be read, with the fix", async () => {
    app = createDouble({ answers: { [LIST]: execOk("", 128, "fatal: not a git repository") } }).install();
    expect(await loadList("/p")).toMatchObject({ ok: false, fix: "Open an agent in a git repository, then press r." });
  });

  it("reads a file's patch once, on demand, both paths of a rename, never a binary", async () => {
    app = createDouble({ answers: { [one(["src/a.ts"])]: execOk(aPatch), [one(["old.ts", "new.ts"])]: execOk(renamePatch) } }).install();
    let changes = 0;
    const cache = patchCache(() => changes++);
    cache.drop("/p/shop");
    await cache.want(files[0]);
    await cache.want(files[0]);
    await cache.want(files[1]);
    await cache.want(files[4]);
    expect(gitCalls(app).length).toBe(2);
    expect(gitCalls(app)[0].args[2]).toEqual({ cwd: "/p/shop" });
    const a = cache.get("src/a.ts");
    expect(a?.state === "ok" && a.file.hunks.length).toBe(2);
    const r = cache.get("new.ts");
    expect(r?.state === "ok" && r.file.from).toBe("old.ts");
    expect(cache.get("i.png")).toBeUndefined();
    expect(changes).toBe(5);
  });

  it("drops every patch when the range is read again, and ignores a read from before", async () => {
    app = createDouble({ answers: { [one(["src/a.ts"])]: execOk(aPatch) } }).install();
    const cache = patchCache(() => {});
    cache.drop("/p");
    const pending = cache.want(files[0]);
    cache.drop("/p");
    await pending;
    expect(cache.get("src/a.ts")).toBeUndefined();
    await cache.want(files[0]);
    expect(cache.get("src/a.ts")?.state).toBe("ok");
    cache.drop("/p");
    expect(cache.get("src/a.ts")).toBeUndefined();
  });

  it("says when a patch read fails, or the file has no changes any more, and reads again on asking", async () => {
    app = createDouble({ answers: { [one(["src/a.ts"])]: refuse("`review` may not run `git`", 'add "git" to [requires] spawn'), [one(["del.ts"])]: execOk("") } }).install();
    const cache = patchCache(() => {});
    cache.drop("/p");
    await cache.want(files[0]);
    expect(cache.get("src/a.ts")).toEqual({ state: "failed", why: "`review` may not run `git`", fix: 'add "git" to [requires] spawn' });
    await cache.want(files[2]);
    expect(cache.get("del.ts")).toEqual({ state: "failed", why: "del.ts has no changes now.", fix: "Press r to read the diff again." });
    await cache.want(files[0], true);
    expect(gitCalls(app).length).toBe(3);
  });
});

describe("new files, against empty", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const LIST = `exec git ${LIST_ARGS.join(" ")}`;
  const DIFF = `exec git ${DIFF_ARGS.join(" ")}`;
  const UNTRACKED = `exec git ${UNTRACKED_ARGS.join(" ")}`;
  const fresh = (p: string) => `exec git ${newFileArgs(p).join(" ")}`;
  // `git diff --no-index -- /dev/null notes.md`, which exits 1 when the two differ.
  const NOTES = ["diff --git a/notes.md b/notes.md", "new file mode 100644", "index 0000000..3b18e51", "--- /dev/null", "+++ b/notes.md", "@@ -0,0 +1,2 @@", "+first", "+second", ""].join("\n");

  it("reads a new file's patch, exit 1 being git's 'they differ', and a comment quotes its line", async () => {
    app = createDouble({ answers: { [fresh("notes.md")]: execOk(NOTES, 1) } }).install();
    const r = await loadNewPatch("/p", "notes.md");
    expect(r.ok && r.files.map((f) => [f.path, f.hunks.length, f.from])).toEqual([["notes.md", 1, undefined]]);
    const f = r.ok ? r.files[0] : undefined;
    expect(setLineComment([], f!, "new", 1, "why?")).toMatchObject([{ path: "notes.md", header: "L:new:1", where: "line 2", text: "why?", quote: "second" }]);
  });

  it("says why a new file could not be read", async () => {
    app = createDouble({ answers: { [fresh("x")]: execOk("", 128, "fatal: could not read x") } }).install();
    expect(await loadNewPatch("/p", "x")).toMatchObject({ ok: false, why: "fatal: could not read x" });
  });

  it("the cache reads a listed new file against empty", async () => {
    app = createDouble({ answers: { [LIST]: execOk(""), [UNTRACKED]: execOk("notes.md\n"), [fresh("notes.md")]: execOk(NOTES, 1) } }).install();
    const l = await loadList("/p");
    const cache = patchCache(() => {});
    cache.drop("/p");
    await cache.want(l.ok ? l.files[0] : (undefined as never));
    const s = cache.get("notes.md");
    expect(s?.state === "ok" && s.file.hunks[0].lines).toEqual(["+first", "+second"]);
  });

  it("lists the first NEW_MAX new files and names the rest", async () => {
    const many = Array.from({ length: NEW_MAX + 2 }, (_, i) => `n${i}.txt`);
    app = createDouble({ answers: { [LIST]: execOk(""), [UNTRACKED]: execOk(many.join("\n")) } }).install();
    const l = await loadList("/p");
    expect(l.ok && [l.files.length, l.untracked]).toEqual([NEW_MAX, many.slice(NEW_MAX)]);
  });

  it("the terminal's diff holds the new files' hunks; one that cannot be read is named", async () => {
    app = createDouble({ answers: { [DIFF]: execOk(""), [UNTRACKED]: execOk("notes.md\nbad.bin\n"), [fresh("notes.md")]: execOk(NOTES, 1) } }).install();
    const d = await loadDiff("/p");
    expect(d.ok && [flatten(d.files).length, d.untracked]).toEqual([1, ["bad.bin"]]);
  });

  it("checks a queue's comments on a new file against it, not against nothing", async () => {
    const ask = `exec git ${[...UNTRACKED_ARGS, "--", "notes.md"].join(" ")}`;
    app = createDouble({ answers: { [`exec git ${patchArgs(["notes.md"]).join(" ")}`]: execOk(""), [ask]: execOk("notes.md\n"), [fresh("notes.md")]: execOk(NOTES, 1) } }).install();
    const fs = await loadCommented("/p", ["notes.md"]);
    const c: Comment = { path: "notes.md", header: "L:new:1", where: "line 2", text: "why?", quote: "second" };
    expect(fs && moved(c, fs)).toBe(false);
  });
});

describe("the feedback queue", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const files = parsePatch(PATCH);
  const t1 = { id: "t1", name: "stripe-retry", cwd: "/p/shop", machine: "local" };
  const t2 = { id: "t2", name: "node22", cwd: "/p/api", machine: "local" };
  const one = setLineComment([], files[0], "new", 1, "why two?");
  const many = (n: number) => Array.from({ length: n }, (_, i): Comment => ({ path: "a.ts", header: `L:new:${i}`, where: `line ${i + 1}`, text: `c${i}` }));

  it("keeps comments per agent, in order, and drops an agent with none", () => {
    let q: Queue = putAgent({}, t1, one, "");
    q = putAgent(q, t2, many(2), "note");
    q = putAgent(q, t1, [...one, ...many(1)], "");
    expect(Object.keys(q)).toEqual(["t1", "t2"]);
    expect(queuedCount(q)).toBe(4);
    expect(putAgent(q, t1, [], "kept?")).not.toHaveProperty("t1");
  });

  it("takes out what was sent, and keeps what was written meanwhile", () => {
    const q = putAgent({}, t1, many(3), "note");
    const after = dropSent(q, "t1", many(2));
    expect(after.t1.comments.map((c) => c.text)).toEqual(["c2"]);
    expect(after.t1.note).toBe("");
    expect(dropSent(q, "t1", many(3))).toEqual({});
  });

  it("shares the queue and its count with the extension's views", () => {
    app = createDouble().install();
    saveQueue(putAgent({}, t1, many(2), ""));
    expect(readQueue().t1.comments).toHaveLength(2);
    expect(app.calls.filter((c) => c.fn === "setShared").map((c) => c.args[0])).toEqual([QUEUE, QUEUED]);
    expect(app.calls.at(-1)!.args).toEqual([QUEUED, 2]);
  });

  it("keeps the queue on disk, and publishes it again after a restart", async () => {
    const q = putAgent({}, t1, many(2), "note");
    app = createDouble().install();
    expect(await keepQueue(q)).toBe(true);
    expect(app.calls.at(-1)).toEqual({ fn: "setStored", args: [QUEUE, q] });
    app.uninstall();
    app = createDouble({ stored: { [QUEUE]: q } }).install();
    expect(readQueue()).toEqual(q);
    expect(restoreQueue()).toBe(true);
    expect(app.calls.at(-1)!.args).toEqual([QUEUED, 2]);
    expect(restoreQueue()).toBe(false);
    app.answers[`setStored ${QUEUE}`] = refuse("`review` would store 65 KB, over the 64 KB an extension keeps", "Store less");
    expect(await keepQueue(q)).toBe(false);
    expect(app.notices.at(-1)).toContain("over the 64 KB");
  });

  it("sends each agent one message, at most 50 comments, the rest stay queued", async () => {
    app = createDouble().install();
    saveQueue(putAgent(putAgent({}, t1, many(PER_MESSAGE + 2), "ship it"), t2, one, ""));
    const r = await sendQueue({ t2: files });
    expect(r).toEqual({ sent: PER_MESSAGE + 1, problems: {} });
    const sends = app.calls.filter((c) => c.fn === "run");
    expect(sends.map((c) => (c.args[1] as string[])[0])).toEqual(["t1", "t2"]);
    expect((sends[0].args[1] as string[])[1]).toBe(formatReview(many(PER_MESSAGE), "ship it"));
    expect(readQueue().t1.comments.map((c) => c.text)).toEqual([`c${PER_MESSAGE}`, `c${PER_MESSAGE + 1}`]);
    expect(readQueue()).not.toHaveProperty("t2");
  });

  it("keeps an agent's comments when the shell refuses, and says why on that agent", async () => {
    app = createDouble({ answers: { "run agent.send": refuse("stripe-retry has exited", "start it again with New agent, then send to the new one") } }).install();
    saveQueue(putAgent({}, t1, one, ""));
    const r = await sendQueue();
    expect(r).toEqual({ sent: 0, problems: { t1: { why: "stripe-retry has exited", fix: "start it again with New agent, then send to the new one" } } });
    expect(readQueue().t1.comments).toEqual(one);
  });

  it("sends only the agents asked for", async () => {
    app = createDouble().install();
    saveQueue(putAgent(putAgent({}, t1, one, ""), t2, one, ""));
    await sendQueue({}, ["t2"]);
    expect(Object.keys(readQueue())).toEqual(["t1"]);
  });

  it("keeps the message OK would send: the first 50 comments and the note, kept in step", () => {
    let q = putAgent({}, t1, many(PER_MESSAGE + 3), "ship it");
    expect(q.t1.message).toBe(formatReview(many(PER_MESSAGE), "ship it"));
    q = putAgent({}, t1, many(2), "");
    const before = q.t1.message;
    expect(before).toBe(formatReview(many(2)));
    q = putAgent(q, t1, many(3), "");
    expect(q.t1.message).toBe(formatReview(many(3)));
    expect(q.t1.message).not.toBe(before);
    q = dropSent(q, "t1", many(1));
    expect(q.t1.message).toBe(formatReview(many(3).slice(1)));
  });

  it("review.discard drops that agent only and updates the count; an unknown id changes nothing", async () => {
    app = createDouble().install();
    const stop = serveDiscard();
    saveQueue(putAgent(putAgent({}, t1, many(2), ""), t2, one, ""));
    const shares = () => app!.calls.filter((c) => c.fn === "setShared").length;
    const n = shares();
    expect(await app.runCommand("review.discard", ["nobody"])).toBe(true);
    expect(shares()).toBe(n);
    expect(Object.keys(readQueue())).toEqual(["t1", "t2"]);
    await app.runCommand("review.discard", ["t1"]);
    expect(Object.keys(readQueue())).toEqual(["t2"]);
    expect(app.calls.at(-1)!.args).toEqual([QUEUED, 1]);
    stop();
    expect(await app.runCommand("review.discard", ["t2"])).toBe(false);
  });
});

describe("a comment from another view (review.comment)", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const live = { id: "t1", name: "docs", command: "claude", args: [], cwd: "/p/docs", machine: "local", state: "running" as const, run: null, branch: null };

  it("keeps the same path, place and text once, and a different text beside it", () => {
    let cs = addPlaceComment([], "docs/readme.md", "line 12", "say why");
    cs = addPlaceComment(cs, "docs/readme.md", " line 12 ", " say why ");
    expect(cs).toHaveLength(1);
    expect(addPlaceComment(cs, "docs/readme.md", "line 12", "and how")).toHaveLength(2);
    expect(addPlaceComment(cs, "docs/readme.md", "line 13", "say why")).toHaveLength(2);
  });

  it("reads as the file, then its place and the text, with no hunk", () => {
    const cs = addPlaceComment(addPlaceComment([], "docs/readme.md", "line 12", "say why"), "docs/readme.md", "", "too long");
    expect(formatReview(cs)).toBe("Review of your changes. Please address each comment:\n\ndocs/readme.md\n- line 12: say why\n- too long");
    expect(moved(cs[0], [])).toBe(false);
  });

  it("names what is wrong, with the fix", () => {
    expect(commentProblem(["t9", "a.md", "line 1", "x"], false)?.why).toMatch(/no agent "t9"/);
    expect(commentProblem(["t1", " ", "line 1", "x"], true)?.why).toMatch(/names no file/);
    expect(commentProblem(["t1", "a.md", "line 1", "  "], true)?.why).toMatch(/empty/);
    expect(commentProblem(["t1", "a.md", "line 1", "x"], true)).toBeUndefined();
  });

  it("joins the queue of a live agent, once; a bad call changes nothing and says so", async () => {
    app = createDouble({ state: { agents: [live] } }).install();
    const stop = serveComment();
    await app.runCommand("review.comment", ["t1", "docs/readme.md", "line 12", "say why"]);
    await app.runCommand("review.comment", ["t1", "docs\\readme.md", "line 12", "say why"]);
    expect(readQueue().t1).toMatchObject({ name: "docs", cwd: "/p/docs", comments: [{ path: "docs/readme.md", where: "line 12", text: "say why" }] });
    await app.runCommand("review.comment", ["nobody", "a.md", "line 1", "x"]);
    await app.runCommand("review.comment", ["t1", "a.md", "line 1", ""]);
    expect(Object.keys(readQueue())).toEqual(["t1"]);
    expect(readQueue().t1.comments).toHaveLength(1);
    expect(app.notices).toHaveLength(2);
    stop();
  });
});

describe("Discard asks first (the desktop)", () => {
  it("says how many comments go, for which agent, and the note when there is one", () => {
    const c = { path: "a.ts", header: "@@", where: "", quote: "", text: "fix" } as unknown as Comment;
    const q = { agent: "s1", name: "api", cwd: "/p", machine: "local", comments: [c, c], note: "" };
    expect(discardQuestion(q)).toEqual({ title: "Discard 2 comments?", text: "The review comments queued for api are deleted. This cannot be undone." });
    expect(discardQuestion({ ...q, comments: [c], note: "overall" })).toEqual({
      title: "Discard 1 comment?",
      text: "The review comments queued for api, and the overall note, are deleted. This cannot be undone.",
    });
  });
});

describe("the row menu, the watch and Open file (audit B2, B11)", () => {
  it("the arrows skip rules and disabled items, and stay at the ends", () => {
    const items = [false, null, true, false];
    expect(nextItem(items, -1, 1)).toBe(0);
    expect(nextItem(items, 0, 1)).toBe(3);
    expect(nextItem(items, 3, 1)).toBe(3);
    expect(nextItem(items, 3, -1)).toBe(0);
  });

  it("a change wakes a read unless it is git's own data or a dependency or build folder", () => {
    const wakes = WORKTREE_WATCH.wakes!;
    expect(wakes("C:/p/src/a.ts")).toBe(true);
    expect(wakes("C:/p/.git/index")).toBe(true);
    expect(wakes("C:/p/.git/refs/heads/main")).toBe(true);
    expect(wakes("C:/p/.git/objects/ab/cdef")).toBe(false);
    expect(wakes("C:/p/node_modules/x/index.js")).toBe(false);
    expect(wakes("C:/p/target/debug/a.o")).toBe(false);
  });

  it("Open file opens the file from the repository's top in Files, and says a refusal", async () => {
    const app = createDouble({ answers: { "exec git rev-parse --show-toplevel": execOk("C:/p\n") } }).install();
    expect(await openInFiles("C:/p/sub", "src/a.ts")).toBeUndefined();
    expect(app.calls.find((c) => c.fn === "run")!.args).toEqual(["open-file", ["C:/p/src/a.ts", "C:/p/sub"]]);
    app.answers["run open-file"] = fail("Files is closed: open it, then try again.");
    expect(await openInFiles("C:/p/sub", "src/a.ts")).toContain("Files is closed");
    app.uninstall();
  });
});
