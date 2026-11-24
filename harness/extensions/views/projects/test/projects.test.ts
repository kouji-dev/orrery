import { afterEach, describe, expect, it } from "vitest";
import { createDouble, fail, refuse, type Double } from "@getorrery/app/testing";
import { enterOn, lines, NO_PROJECT, openSaved, toggleFold, type Line, type Project, type SavedAgent } from "../views/projects";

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

describe("enterOn", () => {
  const ls = lines(ps, [...as, agent("old", { project: "docs", missing: true })], "", new Set());
  const find = (n: string) => ls.find((l) => (l.kind === "project" ? `# ${l.name}` : l.agent.name) === n);

  it("folds a project", () => {
    expect(enterOn(find("# shop"))).toEqual({ fold: "shop" });
    expect(enterOn(find("# No project"))).toEqual({ fold: NO_PROJECT });
  });

  it("opens an agent", () => {
    expect(enterOn(find("cart"))).toEqual({ open: "cart" });
  });

  it("says what to do for an agent whose folder is gone, instead of opening it", () => {
    const e = enterOn(find("old"));
    expect(e).toHaveProperty("say");
    expect((e as { say: string }).say).toContain("/w/old");
  });

  it("does nothing on no row", () => {
    expect(enterOn(undefined)).toBeUndefined();
  });
});

describe("openSaved, with the double", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());

  it("runs new-agent with the saved agent's name", async () => {
    app = createDouble().install();
    expect(await openSaved("cart")).toEqual({ ok: true });
    expect(app.calls).toContainEqual({ fn: "run", args: ["new-agent", ["saved:cart"]] });
  });

  it("shows a refusal, and an error with the fix", async () => {
    app = createDouble({ answers: { "run new-agent": refuse("may not", "do this") } }).install();
    expect(await openSaved("cart")).toEqual({ ok: false, why: "may not", fix: "do this" });
    app.answers["run new-agent"] = fail("no launcher `codex`");
    expect(await openSaved("readme")).toMatchObject({ ok: false, why: expect.stringContaining("no launcher"), fix: expect.stringContaining("launcher") });
  });
});
