// Files on the desktop, as reported 2026-12-05: each test reproduces one bug that is now fixed.
// The drawing's half is harness/clients/desktop/tests/files_changes.rs.
import { afterEach, describe, expect, it } from "vitest";
import { createDouble, type Double } from "@getorrery/app/testing";
import { join, listedFolder, loadFile, type Listing } from "../views/files";

describe("a watch event on Windows", () => {
  // The node names the changed path with `/`; the tree keys an open folder by the `\` path it listed.
  const root = "C:\\p\\shop";
  const src = join(root, "src");
  const listings = new Map<string, Listing>([
    [root, { ok: true, entries: [{ name: "src", kind: "dir" }] }],
    [src, { ok: true, entries: [{ name: "a.ts", kind: "file" }] }],
  ]);

  it("names an open folder by the key it was listed under", () => {
    expect(listedFolder("C:/p/shop/src/new.ts", listings)).toBe(src);
    expect(listedFolder("c:\\p\\shop\\new.ts", listings)).toBe(root);
  });

  it("names no folder that is not open", () => {
    expect(listedFolder("C:/p/shop/lib/new.ts", listings)).toBeUndefined();
  });
});

describe("a file that is not UTF-8", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());

  // The node's `lossy` flag decides (panel.test.ts); a text that merely holds U+FFFD is UTF-8 and stays editable.
  it("is told by the node's flag, not by U+FFFD; a binary one is still not shown", async () => {
    app = createDouble({ answers: { "read /p/notes.md": "# Caf\uFFFD\n", "read /p/x.png": "\x89PNG\0\uFFFD" } }).install();
    expect(await loadFile("/p/notes.md")).toEqual({ ok: true, text: "# Caf\uFFFD\n" });
    expect(await loadFile("/p/x.png")).toMatchObject({ ok: false, why: "This looks like a binary file." });
  });
});
