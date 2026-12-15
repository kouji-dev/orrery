// Files on the desktop, as reported 2026-12-05: each test reproduces one bug that is now fixed.
// The drawing's half is harness/clients/desktop/tests/files_changes.rs.
import { afterEach, describe, expect, it } from "vitest";
import { createDouble, type Double } from "@getorrery/app/testing";
import { join, listedFolder, loadFile, reachable, type Listing } from "../views/files";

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

describe("a folder deleted on disk", () => {
  // The refresh of tree.tsx: read the folders `reachable` keeps, drop the rest. Here the root's own re-read says the
  // folder is gone, so one refresh reads it (not found) and the next one never does.
  const root = "C:\\p\\shop";
  const gone = join(root, "old");
  const gone2 = join(gone, "deeper");
  const onDisk = new Map<string, Listing>([[root, { ok: true, entries: [] }]]);
  const notFound: Listing = { ok: false, why: "No such file or directory", fix: "" };

  it("is listed at most once more, then never again", () => {
    let listings = new Map<string, Listing>([
      [root, { ok: true, entries: [{ name: "old", kind: "dir" }] }],
      [gone, { ok: true, entries: [{ name: "deeper", kind: "dir" }] }],
      [gone2, { ok: true, entries: [] }],
    ]);
    const reads: string[] = [];
    const refresh = () => {
      const live = reachable(root, listings);
      listings = new Map([...listings].filter(([k]) => live.has(k)));
      for (const dir of [...listings.keys()]) {
        reads.push(dir);
        listings.set(dir, onDisk.get(dir) ?? notFound);
      }
    };
    refresh();
    refresh();
    refresh();
    expect(reads.filter((d) => d === gone)).toEqual([gone]);
    expect(reads.filter((d) => d === gone2)).toEqual([gone2]);
    expect(reads).toEqual([root, gone, gone2, root, root]);
    expect([...listings.keys()]).toEqual([root]);
  });

  it("is named again by its parent when it comes back, so it is read when expanded", () => {
    const listings = new Map<string, Listing>([[root, { ok: true, entries: [{ name: "old", kind: "dir" }] }]]);
    expect(reachable(root, listings).has(gone)).toBe(true);
    expect(reachable(root, new Map([[root, { ok: true, entries: [] }]])).has(gone)).toBe(false);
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
