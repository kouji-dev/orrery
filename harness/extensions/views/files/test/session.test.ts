import { describe, expect, it } from "vitest";
import { caretText, closeIn, closeOthersIn, crumbs, cycle, dirtyOf, editable, EMPTY, goBack, goForward, LARGE, openIn, RECENT_MAX, titles } from "../views/session";

const opened = (...paths: string[]) => paths.reduce(openIn, EMPTY);

describe("tabs", () => {
  it("opens each file once, after the shown one, and shows it", () => {
    let s = opened("/p/a", "/p/b");
    expect([s.open, s.active]).toEqual([["/p/a", "/p/b"], "/p/b"]);
    s = openIn(openIn(s, "/p/a"), "/p/c");
    expect([s.open, s.active]).toEqual([["/p/a", "/p/c", "/p/b"], "/p/c"]);
    expect(openIn(s, "/p/c").open).toHaveLength(3);
  });

  it("closes a tab and shows its right neighbour, else its left, else none", () => {
    let s = openIn(opened("/a", "/b", "/c"), "/b");
    s = closeIn(s, "/b");
    expect([s.open, s.active]).toEqual([["/a", "/c"], "/c"]);
    s = closeIn(s, "/c");
    expect(s.active).toBe("/a");
    s = closeIn(s, "/a");
    expect([s.open, s.active]).toEqual([[], undefined]);
    expect(closeIn(s, "/zzz")).toBe(s);
  });

  it("closes the others", () => {
    const s = closeOthersIn(opened("/a", "/b", "/c"), "/b");
    expect([s.open, s.active, s.back]).toEqual([["/b"], "/b", []]);
  });

  it("cycles around the ends", () => {
    const s = opened("/a", "/b", "/c");
    expect(cycle(s, 1).active).toBe("/a");
    expect(cycle(s, -1).active).toBe("/b");
    expect(cycle(opened("/a"), 1).active).toBe("/a");
  });
});

describe("back and forward", () => {
  it("goes back through what was shown and forward again; opening drops forward", () => {
    let s = opened("/a", "/b", "/c");
    s = goBack(s);
    expect(s.active).toBe("/b");
    s = goBack(s);
    expect(s.active).toBe("/a");
    expect(goBack(s)).toBe(s);
    s = goForward(s);
    expect(s.active).toBe("/b");
    s = openIn(s, "/d");
    expect(s.forward).toEqual([]);
    expect(goForward(s)).toBe(s);
  });

  it("reopens a closed file on back, and forgets it in the history when closed", () => {
    let s = opened("/a", "/b");
    s = closeIn(s, "/a");
    expect(s.back).toEqual([]);
    s = openIn(s, "/c");
    s = closeIn(s, "/b");
    expect(goBack(openIn(s, "/a")).active).toBe("/c");
  });
});

describe("recent files", () => {
  it("lists the last shown first, each once, at most RECENT_MAX", () => {
    const s = opened("/a", "/b", "/a");
    expect(s.recent).toEqual(["/a", "/b"]);
    const many = opened(...Array.from({ length: RECENT_MAX + 5 }, (_, i) => `/f${i}`));
    expect(many.recent).toHaveLength(RECENT_MAX);
    expect(many.recent[0]).toBe(`/f${RECENT_MAX + 4}`);
  });
});

describe("what is drawn", () => {
  it("cuts the path into the folder and its steps", () => {
    expect(crumbs("/p/shop", "/p/shop/src/a.ts")).toEqual(["shop", "src", "a.ts"]);
    expect(crumbs("C:\\p\\shop\\", "C:\\p\\shop\\a.ts")).toEqual(["shop", "a.ts"]);
    expect(crumbs("/p/shop", "/q/a.ts")).toEqual(["q", "a.ts"]);
  });

  it("names a tab by its file, with its folder when two share a name", () => {
    const t = titles(["/p/src/index.ts", "/p/lib/index.ts", "/p/a.ts"]);
    expect([...t.values()]).toEqual(["index.ts · src", "index.ts · lib", "a.ts"]);
  });

  it("counts the caret from 1, and lists the tabs with unsaved edits", () => {
    expect(caretText({ line: 11, column: 3 })).toBe("Ln 12, Col 4");
    expect(caretText(undefined)).toBe("");
    expect(dirtyOf(["/a", "/b", "/c"], (p) => p !== "/b")).toEqual(["/a", "/c"]);
  });

  it("never saves a file not read, not UTF-8, over 2 MB or an image", () => {
    expect(editable({ ok: true, text: "a" })).toBe(true);
    expect(editable(undefined)).toBe(false);
    expect(editable({ ok: false, why: "gone", fix: "" })).toBe(false);
    expect(editable({ ok: true, text: "a", lossy: true })).toBe(false);
    expect(editable({ ok: true, text: "x".repeat(LARGE + 1) })).toBe(false);
    // Its unsaved text came back after a reload of the view: it can still be saved, unless it is read in parts.
    expect(editable({ ok: true, text: "x".repeat(LARGE + 1), edited: true })).toBe(true);
    // The last part of a large file is short, and is not the file.
    expect(editable({ ok: true, text: "a", big: { size: 30e6, modified: 1, lines: 1, long: false, part: { from: 29e6, to: 30e6 } } })).toBe(false);
    expect(editable({ ok: true, text: "", image: { src: "", bytes: 1 } })).toBe(false);
  });
});
