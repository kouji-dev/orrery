// The desktop dialog's logic: the checkboxes of groups, folders and files, Tree and Flat, a large diff, and
// `[extensions.changes] list` read and written. The drawing is checked headless in the desktop's tests.
import { afterEach, describe, expect, it, vi } from "vitest";
import { createDouble, execOk, type Double } from "@getorrery/app/testing";
import { boxOf, deskRows, fileBox, GIT, grouped, listOf, sums, stage, tooLarge, under, unstage, type FileChange } from "../views/changes";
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

describe("the checkboxes", () => {
  const staged = [f("src/config/queue.ts"), f("src/webhooks/stripe.ts", "modified", 34, 6)];
  const unstaged = [f("src/config/queue.ts", "modified", 5, 2), f("src/config/index.ts", "conflict"), f("docs/README.md", "renamed")];
  const inStaged = new Set(staged.map((c) => c.path));

  it("a staged file is on; an unstaged one is some when part of it is staged, else off", () => {
    expect(staged.map((c) => fileBox(true, c, inStaged))).toEqual(["on", "on"]);
    expect(unstaged.map((c) => fileBox(false, c, inStaged))).toEqual(["some", "off", "off"]);
  });

  it("a group or a folder is on, off or some from its files", () => {
    expect(boxOf(staged.map((c) => fileBox(true, c, inStaged)))).toBe("on");
    expect(boxOf(unstaged.map((c) => fileBox(false, c, inStaged)))).toBe("some");
    expect(boxOf(under(unstaged, "src/config/").map((c) => fileBox(false, c, inStaged)))).toBe("some");
    expect(boxOf(under(unstaged, "docs/").map((c) => fileBox(false, c, inStaged)))).toBe("off");
    expect(boxOf([])).toBe("off");
  });

  it("a folder holds the files under its key only", () => {
    expect(under([f("src/a.ts"), f("src2/b.ts"), f("src/x/c.ts")], "src/").map((c) => c.path)).toEqual(["src/a.ts", "src/x/c.ts"]);
  });

  let app: Double | undefined;
  afterEach(() => app?.uninstall());

  it("a folder's box stages every file it holds in one git run, and unstages them so too", async () => {
    app = createDouble({ answers: { "exec git add -- src/a.ts src/x/c.ts": execOk(""), "exec git reset -q -- src/a.ts src/x/c.ts": execOk("") } }).install();
    const paths = under([f("src/a.ts"), f("src2/b.ts"), f("src/x/c.ts")], "src/").map((c) => c.path);
    expect(await stage("/folder-box", paths)).toEqual({ ok: true });
    expect(await unstage("/folder-box", paths)).toEqual({ ok: true });
    const runs = app.calls.filter((c) => c.fn === "exec" && (c.args[1] as string[])[0] !== "--no-optional-locks");
    expect(runs.map((c) => c.args[1])).toEqual([
      ["add", "--", "src/a.ts", "src/x/c.ts"],
      ["reset", "-q", "--", "src/a.ts", "src/x/c.ts"],
    ]);
  });

  it("sums a group's lines, a binary file counting none", () => {
    expect(sums([f("a", "modified", 3, 1), { path: "b.png", kind: "modified", added: null, deleted: null }, f("c", "added", 4, 0)])).toEqual({ add: 7, del: 1 });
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
