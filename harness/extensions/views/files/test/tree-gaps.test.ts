import { afterEach, describe, expect, it, vi } from "vitest";
import { createDouble, execOk, fail, type Double } from "@getorrery/app/testing";
import { FILTER_CAP, filterPaths, listAll, listedPaths, matchTree, segments, subsequence } from "../views/filter";
import { dataBytes, dropFolder, isImage, loadImage, movePath, moveTarget, sizeText, cannotShow, type Listing } from "../views/files";
import { AUTOSAVE_DELAY, autosaveOf, autosaver, mayAutosave } from "../views/autosave";

describe("the filter's match", () => {
  it("finds the letters in order, any case, spaces ignored", () => {
    expect(subsequence("src/views/Tree.tsx", "vtr")).toEqual([4, 10, 11]);
    expect(subsequence("src/a.ts", "S A")).toEqual([0, 4]);
    expect(subsequence("src/a.ts", "ats")).toEqual([4, 6, 7]);
    expect(subsequence("a.ts", "st a")).toBeNull();
    expect(subsequence("a.ts", "")).toEqual([]);
  });

  it("keeps at most the cap and counts the rest; an empty query matches nothing", () => {
    const paths = Array.from({ length: FILTER_CAP + 7 }, (_, i) => `f${i}.ts`);
    const r = filterPaths(paths, "ts");
    expect(r.matches).toHaveLength(FILTER_CAP);
    expect(r.more).toBe(7);
    expect(filterPaths(paths, "  ")).toEqual({ matches: [], more: 0 });
    expect(filterPaths(["a.md"], "zz")).toEqual({ matches: [], more: 0 });
  });

  it("builds the tree with every folder above a match, opened, folders first", () => {
    const { matches } = filterPaths(["src/b.ts", "src/lib/a.ts", "a.ts", "docs/x.md"], "a");
    const t = matchTree("C:\\p", matches);
    expect(t.items.map((i) => i.label)).toEqual(["src/", "a.ts"]);
    expect(t.items[0].children.map((i) => i.label)).toEqual(["lib/"]);
    expect(t.folders).toEqual(["C:\\p\\src", "C:\\p\\src\\lib"]);
    expect(t.items[0].children[0].children[0].id).toBe("C:\\p\\src\\lib\\a.ts");
    // The letters marked in the row's own name only.
    expect(t.marks.get("C:\\p\\a.ts")).toEqual([0]);
  });

  it("cuts a name into marked runs", () => {
    expect(segments("tree.tsx", [0, 1, 5])).toEqual([
      { text: "tr", on: true },
      { text: "ee.", on: false },
      { text: "t", on: true },
      { text: "sx", on: false },
    ]);
    expect(segments("a")).toEqual([{ text: "a", on: false }]);
  });

  it("searches the folders read when git cannot list", () => {
    const listings = new Map<string, Listing>([
      ["/p", { ok: true, entries: [{ name: "src", kind: "dir" }, { name: "a.ts", kind: "file" }] }],
      ["/p/src", { ok: true, entries: [{ name: "b.ts", kind: "file" }] }],
      ["/p/gone", { ok: false, why: "x", fix: "y" }],
    ]);
    expect(listedPaths("/p", listings)).toEqual(["a.ts", "src/b.ts"]);
  });
});

describe("the filter's list", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const ARGS = "exec git --no-optional-locks ls-files --cached --others --exclude-standard -z";

  it("is git's, every file once; a cut list drops its half path and says so", async () => {
    app = createDouble({ answers: { [ARGS]: execOk("a.ts\0src/b.ts\0a.ts\0") } }).install();
    expect(await listAll("/p")).toEqual({ ok: true, paths: ["a.ts", "src/b.ts"], capped: false });
    app.answers[ARGS] = { code: 0, stdout: "a.ts\0src/b.t", stderr: "", truncated: true };
    expect(await listAll("/p")).toEqual({ ok: true, paths: ["a.ts"], capped: true });
  });

  it("says why for a folder that is no repository, or no git", async () => {
    app = createDouble({ answers: { [ARGS]: execOk("", 128) } }).install();
    expect(await listAll("/p")).toMatchObject({ ok: false, why: expect.stringContaining("not a git repository") });
    app.answers[ARGS] = fail("program not found");
    expect(await listAll("/p")).toEqual({ ok: false, why: "program not found" });
  });
});

describe("the move rules", () => {
  const listings = new Map<string, Listing>([
    ["/p", { ok: true, entries: [{ name: "src", kind: "dir" }, { name: "docs", kind: "dir" }, { name: "a.ts", kind: "file" }] }],
    ["/p/src", { ok: true, entries: [{ name: "lib", kind: "dir" }, { name: "A.TS", kind: "file" }] }],
    ["/p/docs", { ok: true, entries: [] }],
  ]);
  it("moves into another folder, the root too", () => {
    expect(moveTarget("/p", "/p/a.ts", "/p/docs", listings)).toEqual({ to: "/p/docs/a.ts" });
    expect(moveTarget("/p", "/p/src/lib", "/p", listings)).toEqual({ to: "/p/lib" });
  });
  it("does nothing in the folder it is already in", () => {
    expect(moveTarget("/p", "/p/a.ts", "/p", listings)).toBeNull();
  });
  it("refuses a folder into itself or below it, a taken name, and outside the folder", () => {
    expect(moveTarget("/p", "/p/src", "/p/src", listings)).toMatchObject({ why: expect.stringContaining("into itself") });
    expect(moveTarget("/p", "/p/src", "/p/src/lib", listings)).toMatchObject({ why: expect.stringContaining("into itself") });
    expect(moveTarget("/p", "/p/a.ts", "/p/src", listings)).toMatchObject({ why: expect.stringContaining("already in src") });
    expect(moveTarget("/p", "/q/a.ts", "/p/src", listings)).toMatchObject({ why: expect.stringContaining("inside /p") });
    expect(moveTarget("/p", "/p/a.ts", "/q", listings)).toMatchObject({ why: expect.stringContaining("inside /p") });
  });
  it("lands in the folder row under the pointer, a file row's folder, else the root", () => {
    const spots = [
      { id: "/p/src", folder: true, y: 0, h: 22 },
      { id: "/p/src/b.ts", folder: false, y: 22, h: 22 },
    ];
    expect(dropFolder(spots, 10, "/p")).toBe("/p/src");
    expect(dropFolder(spots, 30, "/p")).toBe("/p/src");
    expect(dropFolder(spots, 300, "/p")).toBe("/p");
  });

  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  it("is the app's rename, refused outside the folder before any call", async () => {
    app = createDouble().install();
    expect(await movePath("/p", "/p/a.ts", "/p/docs/a.ts")).toEqual({ ok: true });
    expect(await movePath("/p", "/p/a.ts", "/q/a.ts")).toMatchObject({ ok: false });
    expect(app.calls.map((c) => c.args)).toEqual([["fs.rename", ["/p/a.ts", "/p/docs/a.ts"]]]);
  });
});

describe("images", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  it("knows an image by its name", () => {
    expect(["a.png", "b.JPG", "c.jpeg", "d.gif", "e.webp", "f.svg"].every(isImage)).toBe(true);
    expect(isImage("a.ts") || isImage("png")).toBe(false);
  });
  it("counts a data URL's bytes and says a size", () => {
    expect(dataBytes("data:image/png;base64,AAAA")).toBe(3);
    expect(dataBytes("data:image/png;base64,AA==")).toBe(1);
    expect(sizeText(512)).toBe("512 B");
    expect(sizeText(2048)).toBe("2.0 KB");
    expect(sizeText(5 * 1024 * 1024)).toBe("5.0 MB");
  });
  it("reads an image as a Doc; one too large says its size", async () => {
    app = createDouble({ answers: { "image /p/a.png": "data:image/png;base64,AAAA" } }).install();
    expect(await loadImage("/p/a.png")).toEqual({ ok: true, text: "", image: { src: "data:image/png;base64,AAAA", bytes: 3 } });
    app.answers["image /p/a.png"] = fail("`/p/a.png` is 6000000 bytes, more than the preview shows (5 MiB): open it outside Orrery");
    const d = await loadImage("/p/a.png");
    expect(d).toMatchObject({ ok: false, why: expect.stringContaining("6000000 bytes") });
    expect(cannotShow(d)).toBe("Too large to preview");
  });
});

describe("autosave", () => {
  afterEach(() => vi.useRealTimers());
  const ok = { ok: true, modified: true };

  it("reads the setting, anything unknown as off", () => {
    expect(autosaveOf("delay")).toBe("delay");
    expect(autosaveOf("focus")).toBe("focus");
    expect(autosaveOf(undefined)).toBe("off");
    expect(autosaveOf("always")).toBe("off");
  });

  it("never saves a lossy, large, image, stale or unmodified tab", () => {
    expect(mayAutosave(ok)).toBe(true);
    for (const t of [{ lossy: true }, { large: true }, { image: true }, { stale: true }, { modified: false }, { ok: false }]) expect(mayAutosave({ ...ok, ...t })).toBe(false);
  });

  it("delay: once, a second after the last edit", () => {
    vi.useFakeTimers();
    const save = vi.fn();
    const s = autosaver(() => "delay", save);
    s.edited("/a");
    vi.advanceTimersByTime(AUTOSAVE_DELAY - 100);
    s.edited("/a");
    vi.advanceTimersByTime(AUTOSAVE_DELAY - 100);
    expect(save).not.toHaveBeenCalled();
    vi.advanceTimersByTime(100);
    expect(save).toHaveBeenCalledTimes(1);
    expect(save).toHaveBeenCalledWith("/a");
    vi.advanceTimersByTime(5000);
    expect(save).toHaveBeenCalledTimes(1);
    s.left("/a");
    expect(save).toHaveBeenCalledTimes(1);
  });

  it("delay: a save by hand cancels it; each tab keeps its own", () => {
    vi.useFakeTimers();
    const save = vi.fn();
    const s = autosaver(() => "delay", save);
    s.edited("/a");
    s.edited("/b");
    s.cancel("/a");
    vi.advanceTimersByTime(AUTOSAVE_DELAY);
    expect(save.mock.calls).toEqual([["/b"]]);
  });

  it("focus: on leaving, never on an edit; off: never", () => {
    vi.useFakeTimers();
    const save = vi.fn();
    let mode: "focus" | "off" = "focus";
    const s = autosaver(() => mode, save);
    s.edited("/a");
    vi.advanceTimersByTime(AUTOSAVE_DELAY * 2);
    expect(save).not.toHaveBeenCalled();
    s.left("/a");
    expect(save).toHaveBeenCalledWith("/a");
    mode = "off";
    s.left("/a");
    s.edited("/a");
    vi.advanceTimersByTime(AUTOSAVE_DELAY * 2);
    expect(save).toHaveBeenCalledTimes(1);
  });

  it("stop drops what is pending", () => {
    vi.useFakeTimers();
    const save = vi.fn();
    const s = autosaver(() => "delay", save);
    s.edited("/a");
    s.stop();
    vi.advanceTimersByTime(AUTOSAVE_DELAY);
    expect(save).not.toHaveBeenCalled();
  });
});
