// The Files panel on the desktop (decision 0167 §7, the board's `files-panel` and `files-states`): what each row
// shows of git, what a press does and when, the placeholder rows, and what a file that cannot be shown says.
import { afterEach, describe, expect, it, vi } from "vitest";
import { cannotShow, docOf, parsePorcelain, rowGit, strongest, toItems, type Listing } from "../views/files";
import { DOUBLE_PRESS_MS, pressDo, pressGate } from "../views/press";

describe("a row's git state", () => {
  const s = parsePorcelain(
    " M src/config/index.ts\0UU src/config/queue.ts\0?? test/new.ts\0 D src/legacy/old.ts\0R  docs/b.md\0docs/a.md\0!! dist/\0!! debug.log\0",
    "",
    "4\t2\tsrc/config/index.ts\0" + "-\t-\tassets/logo.png\0" + "1\t1\t\0docs/a.md\0docs/b.md\0",
  );

  it("colours a file by its own state, with its counts", () => {
    expect(rowGit("src/config/index.ts", false, s)).toEqual({ state: "M", add: 4, del: 2 });
    expect(rowGit("src/config/queue.ts", false, s)).toEqual({ state: "U" });
    expect(rowGit("test/new.ts", false, s)).toEqual({ state: "?" });
    expect(rowGit("src/legacy/old.ts", false, s)).toEqual({ state: "D" });
    expect(rowGit("docs/b.md", false, s)).toEqual({ state: "R", add: 1, del: 1 });
    expect(rowGit("src/app.ts", false, s)).toEqual({ state: "" });
  });

  it("gives every folder above a change the strongest state inside it and a count, at any depth", () => {
    expect(rowGit("src", true, s)).toEqual({ state: "U", count: 3 });
    expect(rowGit("src/config", true, s)).toEqual({ state: "U", count: 2 });
    // A folded folder says the same: it is read from git, not from what the tree has listed.
    expect(rowGit("src/legacy", true, s)).toEqual({ state: "D", count: 1 });
    expect(rowGit("test", true, s)).toEqual({ state: "?", count: 1 });
    expect(rowGit("docs", true, s)).toEqual({ state: "R", count: 1 });
    expect(rowGit("lib", true, s)).toEqual({ state: "" });
  });

  it("dims what git ignores, a folder and all it holds", () => {
    expect(rowGit("dist", true, s)).toEqual({ state: "!" });
    expect(rowGit("dist/bundle.js", false, s)).toEqual({ state: "!" });
    expect(rowGit("debug.log", false, s)).toEqual({ state: "!" });
    expect(rowGit("distant.ts", false, s)).toEqual({ state: "" });
  });

  it("ranks conflicted over modified, added, deleted, renamed, untracked", () => {
    expect(strongest("?", "U")).toBe("U");
    expect(strongest("M", "A")).toBe("M");
    expect(strongest("A", "D")).toBe("A");
    expect(strongest("D", "R")).toBe("D");
    expect(strongest("R", "?")).toBe("R");
    expect(strongest(undefined, "?")).toBe("?");
  });
});

describe("a press", () => {
  afterEach(() => vi.useRealTimers());

  it("folds a folder, opens Changes on a changed file, selects any other, opens a file on a double press", () => {
    expect(pressDo(true, true, 1)).toBe("toggle");
    expect(pressDo(true, false, 2)).toBe("toggle");
    expect(pressDo(false, true, 1)).toBe("changes");
    expect(pressDo(false, false, 1)).toBe("select");
    expect(pressDo(false, true, 2)).toBe("open");
    expect(pressDo(false, false, 2)).toBe("open");
  });

  it("holds a single press back until no second one came, so a double press never flashes Changes", () => {
    vi.useFakeTimers();
    const single = vi.fn();
    const double = vi.fn();
    const g = pressGate();
    g.press("a", 1, single, double);
    vi.advanceTimersByTime(DOUBLE_PRESS_MS - 1);
    expect(single).not.toHaveBeenCalled();
    g.press("a", 2, single, double);
    vi.advanceTimersByTime(DOUBLE_PRESS_MS * 2);
    expect(single).not.toHaveBeenCalled();
    expect(double).toHaveBeenCalledTimes(1);

    g.press("a", 1, single, double);
    vi.advanceTimersByTime(DOUBLE_PRESS_MS);
    expect(single).toHaveBeenCalledTimes(1);
  });

  it("counts a second press on the same row as a double even when the row was drawn again (clicks from 1)", () => {
    vi.useFakeTimers();
    const double = vi.fn();
    const g = pressGate();
    // An unchanged file: nothing on one press, still a double on two.
    g.press("b", 1, undefined, double);
    g.press("b", 1, undefined, double);
    expect(double).toHaveBeenCalledTimes(1);
    // Another row's press, or one after the wait, starts again.
    g.press("a", 1, undefined, double);
    g.press("b", 1, undefined, double);
    vi.advanceTimersByTime(DOUBLE_PRESS_MS);
    g.press("b", 1, undefined, double);
    expect(double).toHaveBeenCalledTimes(1);
    g.cancel();
  });
});

describe("the panel's placeholder rows", () => {
  const listings = new Map<string, Listing>([
    ["/p", { ok: true, entries: [{ name: "fixtures", kind: "dir" }, { name: "tmp", kind: "dir" }, { name: "vendor", kind: "dir" }] }],
    ["/p/fixtures", { ok: false, why: "permission denied", fix: "" }],
    ["/p/tmp", { ok: true, entries: [] }],
  ]);
  const under = (items: ReturnType<typeof toItems>, name: string) => items.find((i) => i.id === `/p/${name}`)!.children;

  it("draws a folder being read as a note and three bars on the desktop, one … row in a terminal", () => {
    expect(under(toItems("/p", listings, true), "vendor").map((i) => [i.id, i.label])).toEqual([
      ["/p/vendor\0…", "Loading…"],
      ["/p/vendor\0skel1", ""],
      ["/p/vendor\0skel2", ""],
      ["/p/vendor\0skel3", ""],
    ]);
    expect(under(toItems("/p", listings), "vendor").map((i) => i.label)).toEqual(["…"]);
  });

  it("names why a folder failed, and an empty one", () => {
    expect(under(toItems("/p", listings, true), "fixtures")).toMatchObject([{ id: "/p/fixtures\0✗", label: "✗ permission denied", disabled: true }]);
    expect(under(toItems("/p", listings, true), "tmp")).toMatchObject([{ id: "/p/tmp\0empty", disabled: true }]);
  });
});

describe("a file that cannot be shown", () => {
  it("says binary, or too large, with the read's reason", () => {
    expect(cannotShow(docOf({ ok: true, value: "\x89PNG\0" }))).toBe("Binary file: no preview");
    expect(cannotShow(docOf({ ok: false, error: "`a.bin` is 5000000 bytes, more than a view reads (4 MiB): open it in a terminal" }))).toBe("Too large to show");
    expect(cannotShow(docOf({ ok: false, error: "not connected" }))).toBeUndefined();
    expect(cannotShow(docOf({ ok: true, value: "text" }))).toBeUndefined();
  });

  it("keeps the node's not-UTF-8 flag, and a UTF-8 file holding U+FFFD stays editable", () => {
    expect(docOf({ ok: true, value: "# Caf�\n", lossy: true })).toEqual({ ok: true, text: "# Caf�\n", lossy: true });
    expect(docOf({ ok: true, value: "a � b" })).toEqual({ ok: true, text: "a � b" });
  });
});
