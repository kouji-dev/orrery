import { afterEach, describe, expect, it } from "vitest";
import { createDouble, fail, refuse, type Double } from "@getorrery/app/testing";
import { isModified, openFile, resolvePath, saveFile, toDisk } from "../views/editor";

describe("resolvePath", () => {
  it("puts a relative path inside the agent's folder, with its separator", () => {
    expect(resolvePath("/p/shop", "src/a.ts")).toBe("/p/shop/src/a.ts");
    expect(resolvePath("/p/shop/", "./a.ts")).toBe("/p/shop/a.ts");
    expect(resolvePath("C:\\p\\shop", "a.ts")).toBe("C:\\p\\shop\\a.ts");
  });
  it("keeps an absolute path", () => {
    expect(resolvePath("/p", "/etc/hosts")).toBe("/etc/hosts");
    expect(resolvePath("/p", "C:\\x.ts")).toBe("C:\\x.ts");
  });
});

describe("toDisk and isModified", () => {
  it("keep the file's line ends and its final newline", () => {
    expect(toDisk("a\nb", "x\r\ny\r\n")).toBe("a\r\nb\r\n");
    expect(toDisk("a\nb", "x\ny")).toBe("a\nb");
    expect(isModified("a\nb\n", "a\r\nb\r\n")).toBe(false); // the Editor's \n of a CRLF file
    expect(isModified("a\nc\n", "a\r\nb\r\n")).toBe(true);
  });
});

describe("with the double", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());

  it("opens text, and refuses a binary file", async () => {
    app = createDouble({ answers: { "read /p/a.ts": "a", "read /p/b.bin": "\0\0" } }).install();
    expect(await openFile("/p/a.ts")).toEqual({ ok: true, text: "a" });
    expect(await openFile("/p/b.bin")).toMatchObject({ ok: false, why: "This looks like a binary file." });
  });

  it("saves when the file on disk is still what was read", async () => {
    app = createDouble({ answers: { "read /p/a.ts": "old" } }).install();
    expect(await saveFile("/p/a.ts", "new", "old", false)).toEqual({ ok: true });
    expect(app.writes).toEqual([{ path: "/p/a.ts", text: "new" }]);
  });

  it("does not overwrite a change made on disk since, until asked again", async () => {
    app = createDouble({ answers: { "read /p/a.ts": "the agent's edit" } }).install();
    expect(await saveFile("/p/a.ts", "mine", "old", false)).toEqual({ ok: false, conflict: true });
    expect(app.writes).toEqual([]);
    expect(await saveFile("/p/a.ts", "mine", "old", true)).toEqual({ ok: true });
    expect(app.writes).toEqual([{ path: "/p/a.ts", text: "mine" }]);
  });

  it("a disk that already holds the text is no conflict", async () => {
    app = createDouble({ answers: { "read /p/a.ts": "mine" } }).install();
    expect(await saveFile("/p/a.ts", "mine", "old", false)).toEqual({ ok: true });
    expect(app.writes).toEqual([]);
  });

  it("shows a refused write with its fix, and a lost machine", async () => {
    app = createDouble({
      answers: { "read /p/a.ts": "old", "write /p/a.ts": refuse("`editor` may not write /p/a.ts", 'add "workspace" to [requires] write') },
    }).install();
    expect(await saveFile("/p/a.ts", "new", "old", false)).toEqual({
      ok: false,
      why: "`editor` may not write /p/a.ts",
      fix: 'add "workspace" to [requires] write',
    });
    app.answers["read /p/a.ts"] = fail("not connected");
    expect(await saveFile("/p/a.ts", "new", "old", false)).toMatchObject({ ok: false, why: "not connected" });
  });
});

describe("diagnostics from this extension's own process", () => {
  it("reads LSP diagnostics as lines people count from 1, errors first by line", async () => {
    const { readDiagnostics, diagnosticsLine } = await import("../views/editor");
    const items = readDiagnostics([
      { range: { start: { line: 11, character: 2 } }, severity: 2, message: "unused variable `x`" },
      { range: { start: { line: 3, character: 0 } }, severity: 1, message: "expected `;`\nsecond line" },
    ]);
    expect(items).toEqual([
      { line: 4, severity: "error", message: "expected `;`", range: { start: { line: 3, column: 0 }, end: { line: 3, column: 0 } } },
      { line: 12, severity: "warning", message: "unused variable `x`", range: { start: { line: 11, column: 2 }, end: { line: 11, column: 2 } } },
    ]);
    expect(diagnosticsLine(items)).toBe("1 error · 1 warning · line 4: expected `;`");
    expect(diagnosticsLine([])).toBe("No problems");
    expect(readDiagnostics({ diagnostics: [{ message: "m" }] })).toMatchObject([{ line: 1, severity: "error", message: "m" }]);
    expect(readDiagnostics("nonsense")).toEqual([]);
  });

  it("asks the process and says the fix when it cannot answer", async () => {
    const { diagnose } = await import("../views/editor");
    const app = createDouble({ answers: { "call diagnostics": refuse("`lsp` has no server for .xyz", "install one") } }).install();
    expect(await diagnose("/p/a.xyz")).toEqual({ ok: false, why: "`lsp` has no server for .xyz", fix: "install one" });
    app.uninstall();
    const ok = createDouble({ answers: { "call diagnostics": [] } }).install();
    expect(await diagnose("/p/a.ts")).toEqual({ ok: true, items: [] });
    ok.uninstall();
  });
});

describe("the language server's answers", () => {
  it("marks a diagnostic's whole range in the Editor's shape", async () => {
    const { readDiagnostics, marks } = await import("../views/editor");
    const items = readDiagnostics([
      { range: { start: { line: 2, character: 4 }, end: { line: 2, character: 9 } }, severity: 3, message: "note", source: "rustc" },
    ]);
    expect(marks(items)).toEqual([{ range: { start: { line: 2, column: 4 }, end: { line: 2, column: 9 } }, severity: "info", message: "note" }]);
  });

  it("reads places, symbols and the status, dropping what is malformed", async () => {
    const { readPlaces, readSymbols, readStatus, readHover } = await import("../views/editor");
    expect(readPlaces([{ uri: "file:///a", path: "/a", line: 3, character: 1 }, { uri: "x" }, null])).toEqual([{ path: "/a", line: 3, character: 1 }]);
    expect(readPlaces("nope")).toEqual([]);
    expect(readSymbols([{ name: "open", kind: "method", line: 4, character: 2, container: "Shop" }, { kind: "x" }])).toEqual([
      { name: "open", kind: "method", line: 4, character: 2, container: "Shop" },
    ]);
    expect(readStatus({ server: "rust-analyzer", language: "rust", state: "indexing", progress: "Indexing" })).toEqual({
      server: "rust-analyzer",
      language: "rust",
      state: "indexing",
      progress: "Indexing",
    });
    expect(readStatus({ state: "weird" }).state).toBe("not started");
    expect(readHover({ contents: "  fn main()\n" })).toBe("fn main()");
    expect(readHover(null)).toBe("");
  });

  it("groups the outline by kind in first-seen order, by line, and filters by name", async () => {
    const { outline } = await import("../views/editor");
    const syms = [
      { name: "Shop", kind: "struct", line: 1, character: 0 },
      { name: "open", kind: "method", line: 9, character: 0 },
      { name: "close", kind: "method", line: 5, character: 0 },
    ];
    expect(outline(syms, "").map((g) => [g.kind, g.items.map((s) => s.name)])).toEqual([
      ["struct", ["Shop"]],
      ["method", ["close", "open"]],
    ]);
    expect(outline(syms, "OPE").map((g) => g.items.map((s) => s.name))).toEqual([["open"]]);
    expect(outline(syms, "op").map((g) => g.items.map((s) => s.name))).toEqual([["Shop"], ["open"]]);
    expect(outline([], "")).toEqual([]);
  });

  it("says which server, starting, indexing; nothing when none serves the file; and the 2 MB limit", async () => {
    const { statusText } = await import("../views/editor");
    const st = (state: string, progress?: string) => ({ ok: true as const, value: { server: "rust-analyzer", language: "rust", state: state as any, progress } });
    expect(statusText(st("ready"), false)).toBe("rust-analyzer");
    expect(statusText(st("starting"), false)).toBe("rust-analyzer · starting…");
    expect(statusText(st("indexing", "Indexing"), false)).toBe("rust-analyzer · indexing: Indexing…");
    expect(statusText(st("indexing"), false)).toBe("rust-analyzer · indexing…");
    expect(statusText({ ok: false, why: "no language server is configured for .xyz files", fix: "" }, false)).toBe("");
    expect(statusText(undefined, false)).toBe("Asking the language server…");
    expect(statusText(st("ready"), true)).toMatch(/Over 2 MB/);
  });

  it("knows the same file however its path is written, and names a place from the folder", async () => {
    const { samePath, placeText } = await import("../views/editor");
    expect(samePath("C:\\p\\a.rs", "c:/p/a.rs")).toBe(true);
    expect(samePath("/p/A.rs", "/p/a.rs")).toBe(false);
    expect(placeText("/p/shop", { path: "/p/shop/src/a.rs", line: 11 })).toBe("src/a.rs:12");
    expect(placeText("C:\\p", { path: "C:\\p\\a.rs", line: 0 })).toBe("a.rs:1");
    expect(placeText("/p", { path: "/elsewhere/b.rs", line: 2 })).toBe("/elsewhere/b.rs:3");
  });

  it("reads a hover's markdown without fences, cut to its lines", async () => {
    const { hoverLines } = await import("../views/editor");
    expect(hoverLines("```rust\nfn main()\n```\n\n\nThe entry point.\n", 10)).toBe("fn main()\n\nThe entry point.");
    expect(hoverLines("a\nb\nc", 2)).toBe("a\nb\n…");
  });

  it("asks the process with the caret and the folder, and passes its refusal on as it is", async () => {
    const { definitionAt, statusOf } = await import("../views/editor");
    const app = createDouble({
      answers: {
        "call definition": [{ uri: "file:///p/b.rs", path: "/p/b.rs", line: 9, character: 4 }],
        "call status": fail("no language server is configured for .xyz files (a.xyz): set [extensions.lsp.servers.xyz] command in config.toml"),
      },
    }).install();
    expect(await definitionAt("/p/a.rs", "/p", { line: 1, column: 2 })).toEqual({ ok: true, value: [{ path: "/p/b.rs", line: 9, character: 4 }] });
    expect(app.calls).toContainEqual({ fn: "call", args: ["definition", { path: "/p/a.rs", root: "/p", line: 1, character: 2 }] });
    const s = await statusOf("/p/a.xyz", "/p");
    expect(s).toMatchObject({ ok: false, fix: "" });
    expect(!s.ok && s.why).toMatch(/\[extensions\.lsp\.servers\.xyz\] command/);
    app.uninstall();
  });
});
