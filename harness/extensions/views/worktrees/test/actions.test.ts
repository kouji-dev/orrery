// The actions an agent runs with `orrery command run worktrees.<id>` (audit B24): each against the test double, as
// the app calls it with the asking session's id; one refusal per kind of mistake; the manifest equals the descriptors.
import { readFileSync } from "node:fs";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createDouble, execOk, type Double } from "@getorrery/app/testing";
import type { Agent } from "@getorrery/app";
import { registerActions, SPECS, toToml } from "../views/actions";
import { LIST_ARGS } from "../views/worktrees";

vi.mock("@getorrery/app/ui", () => ({ cleanup: () => {} }));

const agent = (id: string, cwd: string, machine = "local"): Agent => ({ id, name: id, command: "claude", args: [], cwd, machine, state: "running" });
const LIST = `exec git ${LIST_ARGS.join(" ")}`;
const PORCELAIN = ["worktree C:/p/shop", "HEAD aaa", "branch refs/heads/main", "", "worktree C:/p/wt/fix", "HEAD bbb", "branch refs/heads/fix", "locked", "", "worktree C:/p/wt/gone", "HEAD ccc", "detached", "prunable gitdir file points to non-existent location", ""].join("\n");

describe("Worktrees actions", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const start = (agentsOn = [agent("t-01", "C:/focus"), agent("t-02", "C:/p/shop")]) => {
    app = createDouble({ answers: { [LIST]: execOk(PORCELAIN) }, state: { agents: agentsOn, focused: agentsOn[0] } }).install();
    registerActions();
    return app;
  };
  const ask = (id: string, input: Record<string, unknown> = {}, session = "t-02") =>
    app!.runAction(`worktrees.${id}`, input, { kind: "agent", ...(session ? { session } : {}) });

  it("list: every worktree of the asking session's repository, the main one first", async () => {
    start();
    expect(await ask("list")).toEqual({
      ok: true,
      value: {
        worktrees: [
          { path: "C:/p/shop", branch: "main", head: "aaa", main: true, locked: false, prunable: false, bare: false },
          { path: "C:/p/wt/fix", branch: "fix", head: "bbb", main: false, locked: true, prunable: false, bare: false },
          { path: "C:/p/wt/gone", branch: "", head: "ccc", main: false, locked: false, prunable: true, bare: false },
        ],
      },
    });
    expect(app!.calls.find((c) => c.fn === "exec")!.args[2]).toMatchObject({ cwd: "C:/p/shop" });
  });

  it("open: New agent with a listed worktree's folder, whatever its slashes", async () => {
    start();
    expect(await ask("open", { path: "C:\\p\\wt\\fix\\" })).toEqual({ ok: true, value: { opened: true } });
    expect(app!.calls.find((c) => c.fn === "run")!.args).toEqual(["agent.new", ["C:/p/wt/fix"]]);
  });

  it("refuses a folder git does not list, a gone worktree, an unknown session and another machine's, saying what to do", async () => {
    start([agent("t-01", "C:/focus"), agent("t-02", "C:/p/shop"), agent("t-03", "/srv/x", "box")]);
    expect(await ask("open", { path: "C:/Windows" })).toMatchObject({ ok: false, error: expect.stringContaining("not a worktree") });
    expect(await ask("open", { path: "C:/p/wt/gone" })).toMatchObject({ ok: false, error: expect.stringContaining("gone from the disk") });
    expect(await ask("list", {}, "t-09")).toMatchObject({ ok: false, error: expect.stringContaining("t-09 is not open") });
    expect(await ask("list", {}, "t-03")).toMatchObject({ ok: false, error: expect.stringContaining("Focus a session on box") });
    expect(app!.calls.some((c) => c.fn === "run")).toBe(false);
  });
});

describe("the manifest", () => {
  it("holds every action as the code describes it, and nothing destructive", () => {
    const toml = readFileSync(new URL("../orrery.toml", import.meta.url), "utf8").replace(/\r\n/g, "\n");
    expect(toml).toContain(toToml());
    expect(SPECS.map((s) => s.id)).toEqual(["worktrees.list", "worktrees.open"]);
  });
});
