import { afterEach, describe, expect, it } from "vitest";
import { createDouble, fail, refuse, type Double } from "@getorrery/app/testing";
import { isDir, join, loadDir, loadFile, parentOf, relative, serialByKey, sortEntries, toItems, type Listing } from "../views/files";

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

  it("marks folders with a shape, holds a … row in a folder not read yet, and (empty) in an empty one", () => {
    const items = toItems("/p", listings, new Set(["/p/empty"]));
    expect(items.map((i) => i.label)).toEqual(["▾ empty/", "▸ src/", "  a.ts", "  b.ts"]);
    expect(items[0].children).toEqual([{ id: "/p/empty\0empty", label: "(empty)", children: [], disabled: true }]);
    expect(items[1].children[0]).toMatchObject({ label: "…", disabled: true });
    expect(items[2]).toEqual({ id: "/p/a.ts", label: "  a.ts", children: [] });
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

  it("reads a text file, and refuses a binary one", async () => {
    app = createDouble({ answers: { "read /p/a.ts": "const a = 1;\n", "read /p/x.png": "\x89PNG\0\0" } }).install();
    expect(await loadFile("/p/a.ts")).toEqual({ ok: true, text: "const a = 1;\n" });
    expect(await loadFile("/p/x.png")).toMatchObject({ ok: false, why: "This looks like a binary file." });
  });
});
