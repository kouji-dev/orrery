import { afterEach, describe, expect, it } from "vitest";
import { createDouble, fail, refuse, type Double } from "@getorrery/app/testing";
import { openFile, resolvePath, saveFile } from "../views/editor";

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
      { line: 4, severity: "error", message: "expected `;`" },
      { line: 12, severity: "warning", message: "unused variable `x`" },
    ]);
    expect(diagnosticsLine(items)).toBe("1 error · 1 warning · line 4: expected `;`");
    expect(diagnosticsLine([])).toBe("No problems");
    expect(readDiagnostics({ diagnostics: [{ message: "m" }] })).toEqual([{ line: 1, severity: "error", message: "m" }]);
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
