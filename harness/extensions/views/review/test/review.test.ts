import { afterEach, describe, expect, it } from "vitest";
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
  type Comment,
} from "../views/review";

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
  "@@ -5,2 +5,2 @@",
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
      "diff --git a/old.ts b/new.ts\nsimilarity index 90%\nrename from old.ts\nrename to new.ts\n--- a/old.ts\n+++ b/new.ts\n@@ -5,2 +5,2 @@\n-x\n+y\n",
    );
  });

  it("reads an empty diff as no files, and flattens hunks in order", () => {
    expect(parsePatch("")).toEqual([]);
    expect(flatten(files).map((h) => h.hunk.header)).toEqual([
      "@@ -1,3 +1,4 @@",
      "@@ -10 +11,0 @@ fn tail",
      "@@ -5,2 +5,2 @@",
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
    expect(app.calls[0].args[2]).toEqual({ cwd: "/p/shop" });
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
      fix: "Your comments are kept; press s to send again.",
    });
  });
});
