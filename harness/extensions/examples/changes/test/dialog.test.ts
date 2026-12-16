// The desktop dialog's logic: a group's line counts, Tree and Flat, a large diff, and `[extensions.changes] list`
// read and written. The drawing is checked headless in the desktop's tests.
import { afterEach, describe, expect, it, vi } from "vitest";
import { createDouble, type Double } from "@getorrery/app/testing";
import { deskRows, GIT, grouped, listOf, mergedChanges, sums, tooLarge, type FileChange } from "../views/changes";
import { listForm } from "../views/controller";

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
