import { afterEach, describe, expect, it } from "vitest";
import { createDouble, execOk, fail, refuse, type Double } from "@getorrery/app/testing";
import { serveActions } from "../../files/views/actions";
import { byFile, cannotReplace, countHits, gitGrepArgs, globs, inFolder, leftText, MAX, openMatch, parseMatches, replaceAll, replaceIn, replaceInFile, replaceQuestion, rgArgs, rowTop, search, segments } from "../views/search";

describe("parseMatches", () => {
  it("reads path, line and text, without rg's ./ and Windows' \\r", () => {
    expect(parseMatches("./src/a.ts:12:  const login = 1;\r\n.\\b c.md:3:Login here\n").matches).toEqual([
      { path: "src/a.ts", line: 12, text: "const login = 1;" },
      { path: "b c.md", line: 3, text: "Login here" },
    ]);
  });

  it("keeps the first matches and says the rest was cut", () => {
    const out = Array.from({ length: MAX + 3 }, (_, i) => `a.ts:${i + 1}:x`).join("\n");
    const r = parseMatches(out);
    expect([r.matches.length, r.capped]).toEqual([MAX, true]);
    expect(parseMatches("").matches).toEqual([]);
  });
});

describe("with the double", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const RG = `exec rg ${rgArgs("login").join(" ")}`;
  const GG = `exec git ${gitGrepArgs("login").join(" ")}`;

  it("searches with rg in the agent's folder", async () => {
    app = createDouble({ answers: { [RG]: execOk("./a.ts:1:login\n") } }).install();
    expect(await search("/p", "login")).toEqual({ ok: true, tool: "rg", cwd: "/p", matches: [{ path: "a.ts", line: 1, text: "login" }], capped: false });
    expect(app.calls[0].args[2]).toEqual({ cwd: "/p" });
  });

  it("reads rg's exit 1 as no match", async () => {
    app = createDouble({ answers: { [RG]: execOk("", 1) } }).install();
    expect(await search("/p", "login")).toMatchObject({ ok: true, tool: "rg", matches: [] });
  });

  it("falls back to git grep when rg is missing or refused", async () => {
    app = createDouble({ answers: { [RG]: fail("`rg` was not found on this machine's PATH"), [GG]: execOk("a.ts:2:login\n") } }).install();
    expect(await search("/p", "login")).toMatchObject({ ok: true, tool: "git grep", matches: [{ path: "a.ts", line: 2 }] });
    app.answers[RG] = refuse("`search` may not run `rg`", 'add "rg" to [requires] spawn');
    expect(await search("/p", "login")).toMatchObject({ ok: true, tool: "git grep" });
  });

  it("says what to install when rg is missing outside a git repository", async () => {
    app = createDouble({
      answers: { [RG]: fail("`rg` was not found"), [GG]: execOk("", 128, "fatal: not a git repository (or any of the parent directories): .git") },
    }).install();
    expect(await search("/tmp", "login")).toMatchObject({ ok: false, fix: expect.stringContaining("ripgrep") });
  });

  it("shows rg's own error, such as a bad pattern, without trying git grep", async () => {
    app = createDouble({ answers: { [RG]: execOk("", 2, "rg: error parsing flag -e") } }).install();
    expect(await search("/p", "login")).toEqual({ ok: false, why: "rg: error parsing flag -e", fix: "Fix what it says, then press r." });
    expect(app.calls).toHaveLength(1);
  });
});

describe("options", () => {
  it("keeps the terminal's search by default: ignoring case, the text as typed", () => {
    expect(rgArgs("a")).toContain("-i");
    expect(rgArgs("a")).toContain("-F");
    expect(gitGrepArgs("a")).not.toContain("-E");
  });

  it("matches case, whole words and regular expressions when asked", () => {
    const rg = rgArgs("a+", { caseSensitive: true, wholeWord: true, regex: true });
    expect(rg).not.toContain("-i");
    expect(rg).not.toContain("-F");
    expect(rg).toContain("-w");
    expect(gitGrepArgs("a+", { regex: true })).toContain("-E");
  });
});

describe("byFile", () => {
  it("groups matches by file in the order found", () => {
    const m = (path: string, line: number) => ({ path, line, text: "" });
    expect(byFile([m("b", 1), m("a", 2), m("b", 3)]).map((g) => [g.path, g.matches.map((x) => x.line)])).toEqual([
      ["b", [1, 3]],
      ["a", [2]],
    ]);
    expect(byFile([])).toEqual([]);
  });
});

describe("segments", () => {
  it("marks every match, ignoring case by default", () => {
    expect(segments("Login, then login", "login")).toEqual([
      { t: "Login", hit: true },
      { t: ", then ", hit: false },
      { t: "login", hit: true },
    ]);
  });

  it("reads the query as text unless regex is on", () => {
    expect(segments("a.b axb", "a.b")).toEqual([
      { t: "a.b", hit: true },
      { t: " axb", hit: false },
    ]);
    expect(segments("a.b axb", "a.b", { regex: true }).filter((s) => s.hit)).toHaveLength(2);
  });

  it("keeps the line whole for a pattern JavaScript cannot read or that matches nothing", () => {
    expect(segments("x", "(", { regex: true })).toEqual([{ t: "x", hit: false }]);
    expect(segments("x", "y")).toEqual([{ t: "x", hit: false }]);
    expect(segments("ab", "", { regex: true })).toEqual([{ t: "ab", hit: false }]);
  });

  it("honours case and whole words", () => {
    expect(segments("Ab ab", "ab", { caseSensitive: true }).filter((s) => s.hit).map((s) => s.t)).toEqual(["ab"]);
    expect(segments("cab ab", "ab", { wholeWord: true }).filter((s) => s.hit)).toHaveLength(1);
  });
});

describe("opening a match", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());

  it("puts the path inside the folder with the folder's separator", () => {
    expect(inFolder("/p/", "src/a.ts")).toBe("/p/src/a.ts");
    expect(inFolder("C:\\p", "a.ts")).toBe("C:\\p\\a.ts");
  });

  it("runs open-file with the file, the folder and the line, and says why it could not", async () => {
    app = createDouble({ answers: {} }).install();
    expect(await openMatch("/p", { path: "a.ts", line: 1, text: "" })).toBeUndefined();
    expect(app.calls.at(-1)).toMatchObject({ args: ["open-file", ["/p/a.ts", "/p", "1"]] });
    app.answers["run open-file"] = fail("Files is not installed");
    expect(await openMatch("/p", { path: "a.ts", line: 1, text: "" })).toBe("Files is not installed");
  });
});

describe("globs", () => {
  it("passes include and exclude to rg as -g, and to git grep as pathspecs at any depth", () => {
    const o = { include: "*.ts, src/**", exclude: " dist ,," };
    expect(rgArgs("a", o).join(" ")).toContain("-g *.ts -g src/** -g !dist");
    expect(gitGrepArgs("a", o).slice(-4)).toEqual(["--", ":(glob)**/*.ts", ":(glob)src/**", ":(glob,exclude)**/dist"]);
    expect(gitGrepArgs("a", { exclude: "dist" }).slice(-3)).toEqual(["--", ".", ":(glob,exclude)**/dist"]);
    expect(globs("")).toEqual([]);
  });
});

describe("replaceIn", () => {
  it("replaces on the lines asked, keeping each line's ending", () => {
    const text = "foo a\r\nfoo b\nfoo foo\n";
    expect(replaceIn(text, "foo", {}, "bar", [1, 3])).toEqual({ text: "bar a\r\nfoo b\nbar bar\n", count: 3 });
    expect(replaceIn(text, "FOO", {}, "x", "all").count).toBe(4);
    expect(replaceIn(text, "FOO", { caseSensitive: true }, "x", "all").count).toBe(0);
  });

  it("puts the replacement as typed, groups only with a regular expression", () => {
    expect(replaceIn("a1", "a(\\d)", { regex: true }, "b$1", "all").text).toBe("b1");
    expect(replaceIn("a.b", "a.b", {}, "$&$1", "all").text).toBe("$&$1");
  });

  it("changes nothing for a pattern that matches nothing at all, or one JavaScript cannot read", () => {
    expect(replaceIn("abc", "x*", { regex: true }, "-", "all")).toEqual({ text: "abc", count: 0 });
    expect(replaceIn("abc", "(", { regex: true }, "-", "all").count).toBe(0);
  });

  it("counts the hits, and asks with them", () => {
    const ms = [{ path: "a", line: 1, text: "x x" }, { path: "b", line: 2, text: "x" }];
    expect(countHits(ms, "x")).toBe(3);
    expect(replaceQuestion(ms, "x", {}, "y")).toBe("Replace 3 matches in 2 files with “y”?");
  });
});

describe("replacing files, with the double", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());

  const P = { cwd: "/p" };
  const m = (path: string, text: string, line = 1) => ({ path, line, text });
  /** What was asked of Files. */
  const asked = () => app!.calls.filter((c) => c.fn === "run" && c.args[0] === "files.write").map((c) => c.args[1]);
  const written = { "run files.write": { written: true } };

  it("reads and replaces, and Files writes: with what was read, so it can tell another text", async () => {
    app = createDouble({ answers: { ...written, "read /p/a.ts": "foo\nfoo\n" } }).install();
    expect(await replaceInFile(P, [m("a.ts", "foo", 2)], "foo", {}, "bar")).toEqual({ ok: true, count: 1 });
    expect(asked()).toEqual([{ root: "/p", path: "a.ts", base: "foo\nfoo\n", text: "foo\nbar\n" }]);
    expect(app.writes).toEqual([]);
  });

  it("leaves a file whose found line is another one now, also when that line holds the text", async () => {
    app = createDouble({ answers: { ...written, "read /p/a.ts": "// foo of the agent\nfoo()\n" } }).install();
    expect(await replaceInFile(P, [m("a.ts", "foo()")], "foo", {}, "bar")).toMatchObject({ ok: false, why: "It changed since the search." });
    expect(await replaceInFile(P, [m("a.ts", "foo()", 9)], "foo", {}, "bar")).toMatchObject({ ok: false });
    expect(asked()).toEqual([]);
  });

  it("takes a line as found without its indentation, and leaves a file with one rg left out for its length", async () => {
    app = createDouble({ answers: { ...written, "read /p/a.ts": `\t foo \r\n${"x".repeat(400)} foo\r\n` } }).install();
    const ms = parseMatches("./a.ts:1:\t foo \r\n./a.ts:2:[Omitted long matching line]\n").matches;
    expect(await replaceInFile(P, ms, "foo", {}, "bar")).toMatchObject({ ok: false, why: expect.stringContaining("over 300 characters") });
    expect(asked()).toEqual([]);
    expect(await replaceInFile(P, [ms[0]], "foo", {}, "bar")).toEqual({ ok: true, count: 1 });
  });

  it("writes where the search ran, whatever session is in front by then, and nothing from another machine", async () => {
    const on = (cwd: string, machine: string) => ({ focused: { id: "a", name: "a", command: "claude", args: [], cwd, machine, state: "running" as const } });
    app = createDouble({ state: on("/p", "local"), answers: { ...written, [`exec rg ${rgArgs("foo").join(" ")}`]: execOk("a.ts:1:foo\n"), "read /p/a.ts": "foo", "read /q/a.ts": "foo" } }).install();
    const f = await search("/p", "foo");
    if (!f.ok) throw new Error(f.why);
    app.setState(on("/q", "local"));
    expect(await replaceAll(f, f.matches, "foo", {}, "bar")).toMatchObject({ count: 1, left: [] });
    expect(asked()).toEqual([{ root: "/p", path: "a.ts", base: "foo", machine: "local", text: "bar" }]);
    app.setState(on("/p", "mac"));
    expect(await replaceInFile(f, f.matches, "foo", {}, "bar")).toMatchObject({ ok: false, why: expect.stringContaining("on local") });
    expect(asked()).toHaveLength(1);
  });

  it("refuses a path outside the folder, and a file that is not UTF-8 or too large", async () => {
    app = createDouble({ answers: { ...written, "read /p/a.ts": "caf\uFFFD foo", "read /p/big.ts": fail("big.ts is 9 MB, more than a view reads (4 MB)") } }).install();
    expect(await replaceInFile(P, [m("../q.ts", "foo")], "foo", {}, "x")).toMatchObject({ ok: false, why: expect.stringContaining("outside") });
    expect(await replaceInFile(P, [m("/etc/x", "foo")], "foo", {}, "x")).toMatchObject({ ok: false });
    const read = app.bridge.readTextFile;
    app.bridge.readTextFile = async (p) => ({ ...(await read(p)), lossy: true });
    expect(await replaceInFile(P, [m("a.ts", "caf\uFFFD foo")], "foo", {}, "x")).toMatchObject({ ok: false, why: expect.stringContaining("not UTF-8") });
    app.bridge.readTextFile = read;
    expect(await replaceInFile(P, [m("big.ts", "foo")], "foo", {}, "x")).toMatchObject({ ok: false, fix: "Edit it in the session's terminal." });
    expect(asked()).toEqual([]);
  });

  it("goes on after a file it left, and says how many and which", async () => {
    app = createDouble({ answers: { ...written, "read /p/a.ts": "foo foo", "read /p/b.ts": "agent", "read /p/c.ts": "foo", "read /p/d.ts": fail("gone") } }).install();
    const r = await replaceAll(P, ["a.ts", "b.ts", "c.ts", "d.ts"].map((p) => m(p, p === "a.ts" ? "foo foo" : "foo")), "foo", {}, "x");
    expect([r.count, r.files]).toEqual([3, 2]);
    expect(leftText(r.left)).toMatch(/^2 files were not changed:\nb\.ts: It changed since the search\..*\nd\.ts: gone/);
    expect(leftText([])).toBe("");
    expect(leftText(Array.from({ length: 11 }, (_, i) => `${i}`)).split("\n").at(-1)).toBe("and 3 more, still in the results.");
  });

  it("says before anything is asked that Files is off or from before, and asks it once a replace", async () => {
    app = createDouble({ answers: { "run files.write": refuse("no command files.write", "install it"), "read /p/a.ts": "foo", "read /p/b.ts": "foo" } }).install();
    expect(await cannotReplace(P, "a.ts")).toMatch(/through the Files extension.*no command files\.write.*turn on or update Files/);
    expect(asked()).toEqual([{ root: "/p", path: "a.ts", base: "" }]);
    const r = await replaceAll(P, [m("a.ts", "foo"), m("b.ts", "foo")], "foo", {}, "x");
    expect([r.count, r.left.length, asked().length]).toEqual([0, 2, 2]);
    app.answers["run files.write"] = { written: false };
    expect(await cannotReplace(P, "a.ts")).toBeUndefined();
  });

  it("with the real Files: the file as it was goes to its local history, then the new text is written", async () => {
    app = createDouble({ state: { desk: { folders: [], tabs: [], panes: [], sessions: [] } }, answers: { "read /p/a.ts": "foo\n" } }).install();
    const stop = serveActions({ shown: () => "/p", reveal: () => {}, changed: () => {} });
    expect(await cannotReplace(P, "a.ts")).toBeUndefined();
    expect(app.writes).toEqual([]);
    expect(await replaceInFile(P, [m("a.ts", "foo")], "foo", {}, "bar")).toEqual({ ok: true, count: 1 });
    expect(app.writes.map((w) => [w.path.startsWith("/p/.orrery/history/") ? "history" : w.path, w.text])).toEqual([["history", "foo\n"], ["/p/a.ts", "bar\n"], ["history", "bar\n"]]);
    stop();
  });
});

describe("rowTop: where a match's row is in the desktop list, to keep the selected one in view", () => {
  it("counts each file's header above its lines, in the order the list draws them", () => {
    const ms = [
      { path: "a.ts", line: 1, text: "x" },
      { path: "a.ts", line: 9, text: "x" },
      { path: "b.ts", line: 2, text: "x" },
    ];
    expect([0, 1, 2].map((i) => rowTop(ms, i))).toEqual([28, 54, 108]);
    expect(rowTop(ms, 3)).toBe(-1);
    expect(rowTop([], 0)).toBe(-1);
  });
});
