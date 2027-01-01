// The actions an agent runs with `orrery command run review.<id>` (audit B24): each against the test double, as the
// app calls it with the asking session's id; one refusal per kind of mistake; the manifest equals the descriptors.
import { readFileSync } from "node:fs";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createDouble, execOk, type Double } from "@getorrery/app/testing";
import type { Agent } from "@getorrery/app";
import { registerActions, SPECS, toToml } from "../views/actions";
import { LIST_ARGS, readQueue, UNTRACKED_ARGS } from "../views/review";

vi.mock("@getorrery/app/ui", () => ({ cleanup: () => {} }));
// An app from before comments, or this one.
const its = vi.hoisted(() => ({ older: true }));
vi.mock("../views/review", async (real) => {
  const all = await real<typeof import("../views/review")>();
  return { ...all, get threads() { return its.older ? undefined : all.threads; } };
});

const agent = (id: string, cwd: string, machine = "local"): Agent => ({ id, name: id, command: "claude", args: [], cwd, machine, state: "running" });

describe("Review actions", () => {
  let app: Double | undefined;
  afterEach(() => {
    app?.uninstall();
    its.older = true;
  });
  const start = (list = [agent("t-01", "/focus"), agent("t-02", "/agent")]) => {
    app = createDouble({
      answers: { [`exec git ${LIST_ARGS.join(" ")}`]: execOk("3\t1\tsrc/a.ts\0-\t-\ti.png\0"), [`exec git ${UNTRACKED_ARGS.join(" ")}`]: execOk("notes.md\n") },
      state: { agents: list, focused: list[0] },
    }).install();
    registerActions();
    return app;
  };
  const ask = (id: string, input: Record<string, unknown> = {}, session = "t-02") =>
    app!.runAction(`review.${id}`, input, { kind: "agent", ...(session ? { session } : {}) });

  it("add names orrery.thread.add in this app", async () => {
    its.older = false;
    start();
    const r = await ask("add", { path: "src/a.ts", line: 3, text: "Name this better." });
    expect(r).toMatchObject({ ok: false, error: expect.stringContaining("orrery command run orrery.thread.add --input") });
    expect(readQueue()).toEqual({});
    expect(await ask("list")).toMatchObject({ ok: true, value: { comments: [] } });
  });

  it("add still queues in an older one: the comment waits in the asking session's queue, the changed files beside it", async () => {
    start();
    expect(await ask("add", { path: "src\\a.ts", line: 3, text: "Name this better." })).toEqual({ ok: true, value: { queued: 1 } });
    expect(await ask("add", { path: "src/a.ts", text: "Split it." })).toEqual({ ok: true, value: { queued: 2 } });
    expect(readQueue()["t-02"]).toMatchObject({ name: "t-02", cwd: "/agent" });
    expect(await ask("list")).toEqual({
      ok: true,
      value: {
        files: [
          { path: "src/a.ts", added: 3, deleted: 1, binary: false, isNew: false },
          { path: "i.png", added: 0, deleted: 0, binary: true, isNew: false },
          { path: "notes.md", added: 0, deleted: 0, binary: false, isNew: true },
        ],
        more: 0,
        comments: [
          { path: "src/a.ts", where: "line 3", text: "Name this better." },
          { path: "src/a.ts", where: "", text: "Split it." },
        ],
      },
    });
    expect(app!.calls.find((c) => c.fn === "exec")!.args[2]).toMatchObject({ cwd: "/agent" });
    // Nothing is sent: the person sends.
    expect(app!.calls.some((c) => c.fn === "run")).toBe(false);
  });

  it("refuses an empty comment, a path out of the repository, an unknown session and another machine's, saying what to do", async () => {
    start([agent("t-01", "/focus"), agent("t-02", "/agent"), agent("t-03", "/srv", "box")]);
    expect(await ask("add", { path: "a.ts", text: "  " })).toMatchObject({ ok: false, error: expect.stringContaining("The comment is empty") });
    expect(await ask("add", { path: "", text: "x" })).toMatchObject({ ok: false, error: expect.stringContaining("names no file") });
    expect(await ask("add", { path: "../x", text: "x" })).toMatchObject({ ok: false, error: expect.stringContaining("not a path inside") });
    expect(await ask("add", { path: "C:/x", text: "x" })).toMatchObject({ ok: false, error: expect.stringContaining("not a path inside") });
    expect(await ask("list", {}, "t-09")).toMatchObject({ ok: false, error: expect.stringContaining("t-09 is not open") });
    expect(await ask("list", {}, "t-03")).toMatchObject({ ok: false, error: expect.stringContaining("Focus a session on box") });
    expect(readQueue()).toEqual({});
  });
});

describe("the manifest", () => {
  it("holds every action as the code describes it, named apart from the older review.comment", () => {
    const toml = readFileSync(new URL("../orrery.toml", import.meta.url), "utf8").replace(/\r\n/g, "\n");
    expect(toml).toContain(toToml());
    expect(SPECS.map((s) => s.id)).toEqual(["review.list", "review.add"]);
  });
});
