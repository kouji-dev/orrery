import { afterEach, describe, expect, it } from "vitest";
import { createDouble, execOk, fail, refuse, type Double } from "@getorrery/app/testing";
import {
  actionsOn,
  addHint,
  addProject,
  cloneProject,
  gitProblem,
  joinDir,
  nameProblem,
  newProject,
  parentDir,
  parentProblem,
  repoName,
  urlProblem,
  enterOn,
  hintFor,
  iconOf,
  lines,
  NO_PROJECT,
  newAgentHere,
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

  it("folds a project on enter, opens New agent in its folder and can remove it, but not 'No project'", () => {
    expect(enterOn(find("# shop"))).toEqual({ fold: "shop" });
    expect(actionsOn(find("# shop"))).toEqual(["here", "remove"]);
    expect(actionsOn({ kind: "project", key: "p", name: "p", folded: false })).toEqual(["remove"]);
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
    expect(hintFor(find("# shop"), false)).toBe("↵ fold · n agent · x remove");
    expect(hintFor(find("# No project"), false)).toBe("↵ fold · a add project");
    expect(hintFor(undefined, false)).toBe("/ filter · a add project");
    expect(hintFor(find("kept"), true)).toBe("y remove · n keep");
    // The panel's row is 28 cells in its default width: each fits with the cell before it.
    for (const n of ["kept", "cart", "old", "# shop", "# No project"]) expect(hintFor(find(n), false).length).toBeLessThanOrEqual(27);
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

  it("opens New agent in a project's folder, and says how to do it by hand when it fails", async () => {
    app = createDouble().install();
    expect(await newAgentHere("/p/shop")).toMatchObject({ ok: true });
    expect(app.calls).toContainEqual({ fn: "run", args: ["agent.new", ["/p/shop"]] });
    app.answers["run agent.new"] = fail("no such command");
    expect(await newAgentHere("/p/shop")).toMatchObject({ ok: false, fix: expect.stringContaining("/p/shop") });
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

describe("clone and new: what is refused before git runs", () => {
  it("takes https, ssh and git@host URLs and full paths; refuses the rest with the fix", () => {
    for (const u of ["https://github.com/org/repo.git", "ssh://git@host/org/repo", "git@github.com:org/repo.git", "git@host:repo", "C:\\repos\\x", "/srv/x.git", "file:///srv/x"])
      expect(urlProblem(u), u).toBeUndefined();
    for (const u of ["", "repo", "./repo", "../x", "http://host/x", "https://host", "-u=evil", "https://h/a b", "ftp://h/x"]) {
      const p = urlProblem(u);
      expect(p, u).toBeDefined();
      expect(p!.fix.length, u).toBeGreaterThan(0);
    }
    expect(urlProblem("http://host/x")!.fix).toContain("https://");
  });

  it("names the clone after the URL's last part, .git off", () => {
    expect(repoName("https://github.com/org/shop.git")).toBe("shop");
    expect(repoName("git@github.com:org/shop.git/")).toBe("shop");
    expect(repoName("git@host:shop")).toBe("shop");
    expect(repoName("C:\\repos\\shop")).toBe("shop");
  });

  it("refuses a name with separators, . or .., a forbidden character or a leading -", () => {
    expect(nameProblem("my-app")).toBeUndefined();
    for (const n of ["", " ", "a/b", "a\\b", ".", "..", "x..y", "a:b", "a?b", "-x"]) expect(nameProblem(n), n).toBeDefined();
  });

  it("wants the parent as a full path, and joins with its own separator", () => {
    expect(parentProblem("")).toBeDefined();
    expect(parentProblem("code")).toBeDefined();
    expect(parentProblem("C:\\code")).toBeUndefined();
    expect(joinDir("C:\\code\\", "shop")).toBe("C:\\code\\shop");
    expect(joinDir("/home/me/code", "shop")).toBe("/home/me/code/shop");
    expect(joinDir("C:/code", "shop")).toBe("C:/code/shop");
    expect(parentDir("C:\\code\\shop")).toBe("C:\\code");
    expect(parentDir("/srv/shop")).toBe("/srv");
    expect(parentDir(undefined)).toBe("");
  });

  it("says each state's keys on the last row", () => {
    expect(addHint("choose", false)).toBe("f folder · c clone · n new");
    expect(addHint("clone", false)).toBe("↵ clone · esc cancel");
    expect(addHint("clone", true)).toContain("Cloning");
    expect(addHint("new", false)).toBe("↵ create · esc cancel");
    for (const k of ["choose", "folder", "clone", "new"] as const) expect(addHint(k, false).length).toBeLessThanOrEqual(27);
  });

  it("reads git's words: sign-in, network, a folder in use", () => {
    expect(gitProblem("fatal: Authentication failed for 'https://h/x'", "/c/x")).toMatchObject({ why: expect.stringContaining("sign in"), fix: expect.stringContaining("credential helper") });
    expect(gitProblem("git@h: Permission denied (publickey).\nfatal: Could not read from remote repository.", "/c/x").fix).toContain("credential helper");
    expect(gitProblem("fatal: unable to access 'https://h/x/': Could not resolve host: h", "/c/x")).toMatchObject({ why: expect.stringContaining("could not reach"), fix: expect.stringContaining("network") });
    expect(gitProblem("fatal: destination path 'x' already exists and is not an empty directory.", "/c/x").why).toBe("/c/x already exists and is not empty.");
    expect(gitProblem("", "/c/x").why).toContain("said nothing");
  });
});

describe("clone and new, with the double (no git runs)", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const URL = "https://github.com/org/shop.git";

  it("clones into the parent under the URL's name, then saves it", async () => {
    app = createDouble({ answers: { [`exec git clone -- ${URL} shop`]: execOk(""), "run saved.add": { name: "shop" } } }).install();
    expect(await cloneProject(URL, "C:\\code\\")).toEqual({ ok: true, name: "shop" });
    expect(app.calls).toContainEqual({ fn: "exec", args: ["git", ["clone", "--", URL, "shop"], { cwd: "C:\\code" }] });
    expect(app.calls).toContainEqual({ fn: "run", args: ["saved.add", ["project", "C:\\code\\shop"]] });
  });

  it("runs nothing for a refused URL, parent, or a remote agent's machine", async () => {
    app = createDouble({ state: { focused: { id: "t", name: "a", command: "x", args: [], cwd: "/w", machine: "devbox", state: "running" } as never } }).install();
    expect(await cloneProject("repo", "C:\\code")).toMatchObject({ ok: false });
    expect(await cloneProject(URL, "code")).toMatchObject({ ok: false, why: expect.stringContaining("full path") });
    expect(await cloneProject(URL, "C:\\code")).toMatchObject({ ok: false, why: expect.stringContaining("devbox") });
    expect(await newProject("C:\\code", "../x")).toMatchObject({ ok: false });
    expect(app.calls.filter((c) => c.fn === "exec" || c.fn === "run")).toEqual([]);
  });

  it("says no git, sign-in, network, cancelled, a missing parent and a refusal, and saves nothing", async () => {
    const key = `exec git clone -- ${URL} shop`;
    app = createDouble({ answers: { [key]: fail("could not run `git`: program not found; check it is installed and on the PATH") } }).install();
    expect(await cloneProject(URL, "C:\\code")).toMatchObject({ ok: false, why: "git is not installed on this computer." });
    app.answers[key] = execOk("", 128, "fatal: Authentication failed for 'https://github.com/org/shop.git/'");
    expect(await cloneProject(URL, "C:\\code")).toMatchObject({ ok: false, fix: expect.stringContaining("credential helper") });
    app.answers[key] = execOk("", 128, "fatal: unable to access 'x': Could not resolve host: github.com");
    expect(await cloneProject(URL, "C:\\code")).toMatchObject({ ok: false, fix: expect.stringContaining("network") });
    app.answers[key] = { code: null, stdout: "", stderr: "", truncated: false } as never;
    expect(await cloneProject(URL, "C:\\code")).toMatchObject({ ok: false, why: expect.stringContaining("stopped") });
    app.answers[key] = fail("`C:\\code` is not a folder on the node's machine: pass an existing `cwd`");
    expect(await cloneProject(URL, "C:\\code")).toMatchObject({ ok: false, why: "C:\\code does not exist on this computer." });
    app.answers[key] = refuse("`projects` may not run `git`", 'add "git" to [requires] spawn');
    expect(await cloneProject(URL, "C:\\code")).toEqual({ ok: false, why: "`projects` may not run `git`", fix: 'add "git" to [requires] spawn' });
    expect(app.calls.some((c) => c.fn === "run")).toBe(false);
  });

  it("makes a new repository where no folder is, then saves it", async () => {
    app = createDouble({
      answers: {
        "exec git --version": fail("`C:\\code\\app` is not a folder on the node's machine: pass an existing `cwd`"),
        "exec git init app": execOk("Initialized empty Git repository"),
        "run saved.add": { name: "app" },
      },
    }).install();
    expect(await newProject("C:\\code", " app ")).toEqual({ ok: true, name: "app" });
    expect(app.calls).toContainEqual({ fn: "exec", args: ["git", ["init", "app"], { cwd: "C:\\code" }] });
    expect(app.calls).toContainEqual({ fn: "run", args: ["saved.add", ["project", "C:\\code\\app"]] });
  });

  it("refuses a folder already there before git init runs", async () => {
    app = createDouble({ answers: { "exec git --version": execOk("git version 2.47") } }).install();
    expect(await newProject("C:\\code", "app")).toMatchObject({ ok: false, why: "C:\\code\\app already exists.", fix: expect.stringContaining("Existing folder") });
    expect(app.calls.some((c) => c.fn === "exec" && (c.args[1] as string[])[0] === "init")).toBe(false);
  });
});

describe("adding a project", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());

  it("saves the folder with saved.add and answers the name the app gave it", async () => {
    app = createDouble({ answers: { "run saved.add": { name: "shop" } } }).install();
    expect(await addProject("  C:/p/shop ")).toEqual({ ok: true, name: "shop" });
    expect(app.calls).toContainEqual({ fn: "run", args: ["saved.add", ["project", "C:/p/shop"]] });
  });

  it("asks for a folder before calling, and shows a refusal or an error with the fix", async () => {
    app = createDouble().install();
    expect(await addProject(" ")).toMatchObject({ ok: false, why: "Type the project's folder." });
    expect(app.calls).toEqual([]);
    app.answers["run saved.add"] = refuse("C:/nope does not exist on this computer", "Type the path of a folder that exists.");
    expect(await addProject("C:/nope")).toEqual({ ok: false, why: "C:/nope does not exist on this computer", fix: "Type the path of a folder that exists." });
    app.answers["run saved.add"] = fail("config-ade.toml: could not be written");
    expect(await addProject("C:/p")).toMatchObject({ ok: false, why: expect.stringContaining("could not be written"), fix: expect.stringContaining("config-ade.toml") });
  });
});
