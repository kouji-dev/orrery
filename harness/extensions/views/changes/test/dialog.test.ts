// The desktop dialog's logic: a group's line counts, Tree and Flat, a large diff, and `[extensions.changes] list`
// read and written. The drawing is checked headless in the desktop's tests.
import { afterEach, describe, expect, it, vi } from "vitest";
import { threads, type Mark } from "@getorrery/app";
import { createDouble, type Double } from "@getorrery/app/testing";
import { deleteAsk, deskRows, diffTints, discardAsk, GIT, grouped, layoutOf, listOf, listWidth, mergedChanges, nextItem, rowMark, spotsOf, sums, tooLarge, type FileChange } from "../views/changes";
import { diffLayout, listForm } from "../views/controller";

const k = vi.hoisted(() => {
  // A signal as nsh's: read it, set it.
  function signal<T>(v: T) {
    const read = () => v;
    read.set = (next: T) => void (v = next);
    return read;
  }
  return { signal, saveSetting: vi.fn(async (_key: string, _value: string): Promise<{ ok: true } | { ok: false; why: string }> => ({ ok: true })) };
});
vi.mock("@getorrery/app/ui", () => ({ cleanup: () => undefined, desktop: true, effect: () => undefined, computed: (f: () => unknown) => f, signal: k.signal, saveSetting: k.saveSetting }));

const f = (path: string, kind: FileChange["kind"] = "modified", added = 1, deleted = 0): FileChange => ({ path, kind, added, deleted });

describe("a group's line counts", () => {
  it("sums a group's lines, a binary file counting none", () => {
    expect(sums([f("a", "modified", 3, 1), { path: "b.png", kind: "modified", added: null, deleted: null }, f("c", "added", 4, 0)])).toEqual({ add: 7, del: 1 });
  });
});

describe("the list's width", () => {
  it("is 360 or 40 % until one is picked, and for a kept value that is not a width", () => {
    for (const bad of [undefined, null, "400", Number.NaN, Infinity, -5, 10]) expect(listWidth(bad, 1100)).toBe(360);
    expect(listWidth(undefined, 700)).toBe(280);
  });
  it("fits a picked width to the room, and gives it back when there is room again", () => {
    expect(listWidth(600, 1100)).toBe(600);
    expect(listWidth(600, 800)).toBe(480);
    expect(listWidth(600, 500)).toBe(240);
    expect(listWidth(600, 0)).toBe(600);
  });
});

describe("a file's threads", () => {
  const mark = (thread: string, side: "new" | "old", quote: string, more: Partial<Mark> = {}): Mark => ({ thread, place: { file: "a.ts", lines: [2, 2], side, quote }, state: "open", comments: 2, toSend: 1, by: { kind: "person", label: "You", face: "YO", tone: 0 }, ...more });
  it("hang under their line of their own side; one that cannot be found is left out", () => {
    const sides = { old: "one();\ntotal(cart);\n", new: "one();\ntwo();\nsum(cart);\n" };
    expect(spotsOf([mark("n", "new", "sum(cart);"), mark("o", "old", "total(cart);"), mark("gone", "new", "total(cart);")], sides, threads.find)).toEqual([
      { id: "n", side: "new", line: 2, at: { lines: [3, 3], as: "moved" } },
      { id: "o", side: "old", line: 1, at: { lines: [2, 2], as: "same" } },
    ]);
  });
  it("are one circle on the file's row: the open ones, counted together", () => {
    expect(rowMark([mark("r", "new", "x", { state: "resolved" }), mark("a", "new", "x"), mark("b", "new", "x")])).toMatchObject({ thread: "a", comments: 4, toSend: 2 });
    expect(rowMark([mark("r", "new", "x", { state: "resolved" })])).toBeUndefined();
    expect(rowMark()).toBeUndefined();
  });
});

describe("every changed file once", () => {
  it("joins a file staged and unstaged into one row, counts summed", () => {
    expect(mergedChanges([f("a.ts", "modified", 2, 1)], [f("a.ts", "modified", 3, 0)])).toEqual([f("a.ts", "modified", 5, 1)]);
  });

  it("keeps the strongest kind: conflict, deleted, added or untracked, modified, renamed", () => {
    const kind = (a: FileChange["kind"], b: FileChange["kind"]) => mergedChanges([f("x", a)], [f("x", b)])[0].kind;
    expect(kind("added", "modified")).toBe("added");
    expect(kind("modified", "deleted")).toBe("deleted");
    expect(kind("renamed", "modified")).toBe("modified");
    expect(kind("modified", "conflict")).toBe("conflict");
    expect(kind("deleted", "untracked")).toBe("deleted");
  });

  it("keeps where a rename came from, a binary side makes it binary, and sorts by path", () => {
    const renamed = { ...f("b/new.ts", "renamed"), from: "b/old.ts" };
    const bin: FileChange = { path: "b/new.ts", kind: "modified", added: null, deleted: null };
    const out = mergedChanges([f("z.ts"), renamed], [bin, f("a.ts")]);
    expect(out.map((c) => c.path)).toEqual(["a.ts", "b/new.ts", "z.ts"]);
    expect(out[1]).toMatchObject({ from: "b/old.ts", kind: "modified", added: null, deleted: null });
  });
});

describe("Tree and Flat", () => {
  const files = [f("src/payments/stripe.ts"), f("README.md", "added"), f("src/a.ts", "deleted"), { ...f("docs/new.md", "renamed"), from: "docs/old.md" }];

  it("list the same files", () => {
    const paths = (form: "tree" | "flat") => deskRows(files, form, new Set()).flatMap((r) => (r.dir ? [] : [r.change.path])).sort();
    expect(paths("tree")).toEqual(paths("flat"));
    expect(paths("flat")).toHaveLength(files.length);
  });

  it("flat: every row at the first level, its name then its folder, a rename where it came from", () => {
    const flat = deskRows(files, "flat", new Set());
    expect(flat.every((r) => r.depth === 0 && !r.dir)).toBe(true);
    expect(flat.map((r) => [r.name, r.hint])).toEqual([
      ["stripe.ts", "src/payments"],
      ["README.md", undefined],
      ["a.ts", "src"],
      ["new.md", "from docs/old.md"],
    ]);
  });

  it("each kind takes its git state's colour", () => {
    expect([GIT.modified, GIT.added, GIT.untracked, GIT.deleted, GIT.renamed, GIT.conflict, GIT.type, GIT.copied]).toEqual([
      "modified",
      "added",
      "untracked",
      "deleted",
      "renamed",
      "conflicted",
      "modified",
      "added",
    ]);
  });
});

describe("Delete and Discard on a file", () => {
  const failed = { why: "no trash on this drive", fix: "" };

  it("asks in Files' words, then to delete permanently with why", () => {
    expect(deleteAsk(f("src/a.ts"))).toEqual({ title: "Move src/a.ts to the trash?", text: "The file goes to the Recycle Bin or Trash, where it can be restored.", yes: "Move to trash" });
    expect(deleteAsk(f("src/a.ts"), failed)).toEqual({
      title: "Delete src/a.ts permanently?",
      text: "No trash on this drive. The file is deleted for good instead. This cannot be undone.",
      yes: "Delete permanently",
    });
  });

  it("says what a discard does for an edited, renamed, new and deleted file", () => {
    const edited = { title: "Discard the changes to this file?", yes: "Discard" };
    const kept = " The file as it is now goes to the Recycle Bin or Trash first, where it can be restored.";
    expect(discardAsk(f("a.ts"), { there: true })).toEqual({ ...edited, text: `a.ts goes back to its last committed version.${kept}` });
    expect(discardAsk({ ...f("b.ts", "renamed"), from: "a.ts" }, { there: true }).text).toBe(`b.ts goes back to its last committed version, under its old name a.ts.${kept}`);
    for (const kind of ["untracked", "added"] as const) expect(discardAsk(f("n.ts", kind), { there: true }).text).toBe("n.ts is new: it goes to the Recycle Bin or Trash, where it can be restored.");
    expect(discardAsk({ ...f("c.ts", "copied"), from: "a.ts" }, { there: true }).text).toMatch(/^c\.ts is new: /);
    expect(discardAsk(f("a.ts", "deleted"), { there: false }).text).toBe("a.ts goes back to its last committed version.");
    expect(discardAsk(f("a.ts"), { there: true, failed })).toEqual({
      title: "Discard the changes permanently?",
      text: "No trash on this drive. Its edits are lost for good instead. This cannot be undone.",
      yes: "Discard permanently",
    });
    expect(discardAsk(f("n.ts", "untracked"), { there: true, failed }).text).toBe("No trash on this drive. The file is deleted for good instead. This cannot be undone.");
  });

  it("says when a staged version is lost", () => {
    const lost = " You also staged another version of it: that one is not in the file, and is lost.";
    expect(discardAsk(f("a.ts"), { there: true, staged: f("a.ts") }).text.endsWith(lost)).toBe(true);
    expect(discardAsk(f("a.ts"), { there: true, staged: f("a.ts"), failed }).text).toBe(`No trash on this drive. Its edits are lost for good instead.${lost} This cannot be undone.`);
    expect(discardAsk(f("n.ts", "deleted"), { there: false, staged: f("n.ts", "added") }).text).toBe(`n.ts is new, and already deleted from disk: it leaves the list.${lost}`);
  });
});

describe("a large diff", () => {
  it("is folded over 2,000 lines changed, and says how many", () => {
    expect(tooLarge(f("p.json", "modified", 4210, 3987))).toBe(true);
    expect(tooLarge(f("a.ts", "modified", 1000, 1000))).toBe(false);
    expect(tooLarge({ path: "logo.png", kind: "modified", added: null, deleted: null })).toBe(false);
    expect(grouped(8197)).toBe("8,197");
    expect(grouped(12)).toBe("12");
  });
});

describe("[extensions.changes] list", () => {
  let app: Double | undefined;
  afterEach(() => {
    app?.uninstall();
    k.saveSetting.mockClear();
  });

  it("is a tree unless it says flat", () => {
    expect(listOf({})).toBe("tree");
    expect(listOf({ list: "flat" })).toBe("flat");
    expect(listOf({ list: "grid" })).toBe("tree");
  });

  it("is read from the extension's settings, and the switch shows a pick at once and saves it", async () => {
    app = createDouble({ state: { settings: { list: "flat" } } }).install();
    const l = listForm();
    expect(l.form()).toBe("flat");
    l.pick("tree");
    expect(l.form()).toBe("tree");
    expect(k.saveSetting).toHaveBeenCalledWith("list", "tree");
    l.pick("tree");
    expect(k.saveSetting).toHaveBeenCalledTimes(1);
  });

  it("a refused save is said, the pick holding for the run", async () => {
    app = createDouble().install();
    k.saveSetting.mockResolvedValueOnce({ ok: false, why: "config.toml could not be written. Try again" });
    const l = listForm();
    l.pick("flat");
    await new Promise((r) => setTimeout(r, 0));
    expect(l.form()).toBe("flat");
    expect(app.notices.join(" ")).toMatch(/not saved: config\.toml could not be written/);
  });
});

describe("[extensions.changes] diff", () => {
  let app: Double | undefined;
  afterEach(() => {
    app?.uninstall();
    k.saveSetting.mockClear();
  });

  it("is unified unless it says split", () => {
    expect(layoutOf({})).toBe("unified");
    expect(layoutOf({ diff: "split" })).toBe("split");
    expect(layoutOf({ diff: "wide" })).toBe("unified");
  });

  it("is remembered: read from the settings, a pick shown at once and saved", async () => {
    app = createDouble({ state: { settings: { diff: "split" } } }).install();
    const l = diffLayout();
    expect(l.form()).toBe("split");
    l.pick("unified");
    expect(l.form()).toBe("unified");
    expect(k.saveSetting).toHaveBeenCalledWith("diff", "unified");
  });

  it("a refused save says Side by side holds for the run", async () => {
    app = createDouble().install();
    k.saveSetting.mockResolvedValueOnce({ ok: false, why: "config.toml could not be written. Try again" });
    diffLayout().pick("split");
    await new Promise((r) => setTimeout(r, 0));
    expect(app.notices.join(" ")).toMatch(/Side by side holds until Changes closes, but was not saved/);
  });
});

describe("the diff's colours follow the theme", () => {
  it("takes the add and delete inks from the palette, tinted for rows and words", () => {
    expect(diffTints({ ok: "#1a6b35", er: "#a63938" })).toEqual({
      add: "#1a6b35",
      del: "#a63938",
      addBg: "#1a6b3538",
      delBg: "#a6393838",
      addWord: "#1a6b3566",
      delWord: "#a6393866",
    });
  });
});

describe("the row menu's arrows", () => {
  // Open diff, Open file, rule, Rename (disabled), rule, Discard.
  const items = [false, false, null, true, null, false];
  it("move to the next enabled item, past rules and disabled ones, and stop at the ends", () => {
    expect(nextItem(items, -1, 1)).toBe(0);
    expect(nextItem(items, 1, 1)).toBe(5);
    expect(nextItem(items, 5, -1)).toBe(1);
    expect(nextItem(items, 5, 1)).toBe(5);
    expect(nextItem(items, 0, -1)).toBe(0);
  });
});
