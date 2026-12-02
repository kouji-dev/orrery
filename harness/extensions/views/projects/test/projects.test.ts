import { afterEach, describe, expect, it } from "vitest";
import { createDouble, fail, refuse, type Double } from "@getorrery/app/testing";
import {
  actionsOn,
  enterOn,
  hintFor,
  iconOf,
  lines,
  NO_PROJECT,
  openAgent,
  removedText,
  removeSaved,
  toggleFold,
  type Line,
  type Project,
  type SavedAgent,
} from "../views/projects";

const agent = (name: string, more: Partial<SavedAgent> = {}): SavedAgent => ({
  name,
  launcher: "claude",
  folder: `/w/${name}`,
  session: false,
  missing: false,
  ...more,
});
const ps: Project[] = [
  { name: "shop", path: "/p/shop" },
  { name: "docs", path: "/p/docs" },
];
const as: SavedAgent[] = [
  agent("checkout-fix", { project: "shop", branch: "feat/checkout" }),
  agent("loose"),
  agent("readme", { project: "docs", launcher: "codex" }),
  agent("cart", { project: "shop" }),
  agent("orphan", { project: "gone-project" }),
];
const names = (ls: Line[]) => ls.map((l) => (l.kind === "project" ? `# ${l.name}` : l.agent.name));

describe("lines", () => {
  it("groups agents under their project in config order, the ones with no project last", () => {
    expect(names(lines(ps, as, "", new Set()))).toEqual([
      "# shop", "checkout-fix", "cart",
      "# docs", "readme",
      "# No project", "loose", "orphan",
    ]);
  });

  it("shows a project with no agents, and no 'No project' when every agent has one", () => {
    expect(names(lines(ps, [as[0]], "", new Set()))).toEqual(["# shop", "checkout-fix", "# docs"]);
  });

  it("is empty with nothing saved", () => {
    expect(lines([], [], "", new Set())).toEqual([]);
  });

  it("hides a folded project's agents", () => {
    const ls = lines(ps, as, "", new Set(["shop", NO_PROJECT]));
    expect(names(ls)).toEqual(["# shop", "# docs", "readme", "# No project"]);
    expect(ls[0]).toMatchObject({ kind: "project", folded: true });
  });

  it("filters by agent name in any case, keeping its project", () => {
    expect(names(lines(ps, as, "CART", new Set()))).toEqual(["# shop", "cart"]);
  });

  it("filters by project name, keeping all its agents, and ignores folds while filtering", () => {
    expect(names(lines(ps, as, "shop", new Set(["shop"])))).toEqual(["# shop", "checkout-fix", "cart"]);
  });

  it("does not match the 'No project' label itself", () => {
    expect(names(lines(ps, as, "no project", new Set()))).toEqual([]);
  });
});

describe("toggleFold", () => {
  it("folds and unfolds", () => {
    const once = toggleFold(new Set(), "shop");
    expect([...once]).toEqual(["shop"]);
    expect([...toggleFold(once, "shop")]).toEqual([]);
  });
});

describe("what a row can do", () => {
  const saved = [...as, agent("old", { project: "docs", missing: true }), agent("kept", { project: "shop", session: true })];
  const ls = lines(ps, saved, "", new Set());
  const find = (n: string) => ls.find((l) => (l.kind === "project" ? `# ${l.name}` : l.agent.name) === n);

  it("resumes an agent with a session, runs any agent, removes any; enter does the first", () => {
    expect(actionsOn(find("kept"))).toEqual(["resume", "run", "remove"]);
    expect(actionsOn(find("cart"))).toEqual(["run", "remove"]);
    expect(enterOn(find("kept"))).toEqual({ act: "resume" });
    expect(enterOn(find("cart"))).toEqual({ act: "run" });
  });

  it("only removes an agent whose folder is gone, and enter says what to do", () => {
    expect(actionsOn(find("old"))).toEqual(["remove"]);
    const e = enterOn(find("old"));
    expect(e).toHaveProperty("say");
    expect((e as { say: string }).say).toContain("/w/old");
  });

  it("folds a project on enter and can remove it, but not 'No project'", () => {
    expect(enterOn(find("# shop"))).toEqual({ fold: "shop" });
    expect(actionsOn(find("# shop"))).toEqual(["remove"]);
    expect(enterOn(find("# No project"))).toEqual({ fold: NO_PROJECT });
    expect(actionsOn(find("# No project"))).toEqual([]);
  });

  it("does nothing on no row", () => {
    expect(enterOn(undefined)).toBeUndefined();
    expect(actionsOn(undefined)).toEqual([]);
  });

  it("says the selected row's keys on the last row, and the question's while Remove asks", () => {
    expect(hintFor(find("kept"), false)).toBe("↵ resume · n run · x remove");
    expect(hintFor(find("cart"), false)).toBe("↵ run · x remove");
    expect(hintFor(find("old"), false)).toBe("x remove");
    expect(hintFor(find("# shop"), false)).toBe("↵ fold · x remove");
    expect(hintFor(find("# No project"), false)).toBe("↵ fold");
    expect(hintFor(undefined, false)).toBe("/ filter");
    expect(hintFor(find("kept"), true)).toBe("y remove · n keep");
    // The panel's row is 28 cells in its default width: each fits with the cell before it.
    for (const n of ["kept", "cart", "old", "# shop"]) expect(hintFor(find(n), false).length).toBeLessThanOrEqual(27);
  });

  it("shows an agent's launcher's icon, or its launcher's first letter when it has none", () => {
    expect(iconOf(agent("a", { icon: { glyph: "✻", color: "#d97757" } }))).toEqual({ glyph: "✻", color: "#d97757" });
    expect(iconOf(agent("a", { launcher: "mycli" }))).toEqual({ glyph: "M" });
  });

  it("says what a removal kept", () => {
    expect(removedText(find("cart")!)).toBe("✓ cart removed. Its folder and its session are kept.");
    expect(removedText(find("# shop")!)).toBe("✓ shop removed. Its agents stay, under No project.");
  });
});

describe("opening and removing, with the double", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());

  it("opens a saved agent's tab at once: its session, or a new one", async () => {
    app = createDouble({ answers: { "run agent.open": { resumed: true } } }).install();
    expect(await openAgent("cart", false)).toEqual({ ok: true, resumed: true });
    expect(app.calls).toContainEqual({ fn: "run", args: ["agent.open", ["saved:cart"]] });
    await openAgent("cart", true);
    expect(app.calls).toContainEqual({ fn: "run", args: ["agent.open", ["saved:cart", "new"]] });
  });

  it("shows a refusal, and an error with the fix", async () => {
    app = createDouble({ answers: { "run agent.open": refuse("may not", "do this") } }).install();
    expect(await openAgent("cart", false)).toEqual({ ok: false, why: "may not", fix: "do this" });
    app.answers["run agent.open"] = fail("no launcher `codex`");
    expect(await openAgent("readme", false)).toMatchObject({ ok: false, why: expect.stringContaining("no launcher"), fix: expect.stringContaining("launcher") });
  });

  it("removes an agent or a project by name", async () => {
    app = createDouble().install();
    expect(await removeSaved("agent", "cart")).toMatchObject({ ok: true });
    expect(await removeSaved("project", "shop")).toMatchObject({ ok: true });
    expect(app.calls).toContainEqual({ fn: "run", args: ["saved.remove", ["agent", "cart"]] });
    expect(app.calls).toContainEqual({ fn: "run", args: ["saved.remove", ["project", "shop"]] });
    app.answers["run saved.remove"] = fail("config-ade.toml: could not be written");
    expect(await removeSaved("agent", "cart")).toMatchObject({ ok: false, why: expect.stringContaining("could not be written") });
  });
});
