// The actions an agent runs with `orrery command run search.<id>` (audit B24): each against the test double, as the
// app calls it with the asking session's id; one refusal per kind of mistake; the manifest equals the descriptors.
import { readFileSync } from "node:fs";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createDouble, execOk, fail, type Double } from "@getorrery/app/testing";
import type { Agent } from "@getorrery/app";
import { registerActions, SPECS, toToml } from "../views/actions";
import { rgArgs } from "../views/search";

vi.mock("@getorrery/app/ui", () => ({ cleanup: () => {} }));

const agent = (id: string, cwd: string, machine = "local"): Agent => ({ id, name: id, command: "claude", args: [], cwd, machine, state: "running" });

describe("Search actions", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const start = (answers: Record<string, unknown> = {}) => {
    app = createDouble({ answers, state: { agents: [agent("t-01", "/focus"), agent("t-02", "/agent")], focused: agent("t-01", "/focus") } }).install();
    registerActions();
    return app;
  };
  const ask = (id: string, input: Record<string, unknown>, session?: string) => app!.runAction(`search.${id}`, input, { kind: "agent", ...(session ? { session } : {}) });

  it("find: every matching line, searched in the asking session's folder", async () => {
    start({ [`exec rg ${rgArgs("login", { caseSensitive: true, wholeWord: false, regex: false }).join(" ")}`]: execOk("./a.ts:3:login()\n") });
    const r = await ask("find", { query: "login", caseSensitive: true }, "t-02");
    expect(r).toEqual({ ok: true, value: { tool: "rg", matches: [{ path: "a.ts", line: 3, text: "login()" }], capped: false } });
    expect(app!.calls.find((c) => c.fn === "exec")!.args[2]).toEqual({ cwd: "/agent" });
  });

  it("open: the file in Files at its line, in the focused session's folder without a session", async () => {
    start();
    expect(await ask("open", { path: "src/a.ts", line: 12 })).toEqual({ ok: true, value: { opened: true } });
    expect(app!.calls.find((c) => c.fn === "run")!.args).toEqual(["open-file", ["/focus/src/a.ts", "/focus", "12"]]);
  });

  it("refuses an empty search, a path out of the folder, Files closed and an unknown session, saying what to do", async () => {
    start({ "run open-file": fail("Files is closed: open it, then try again.") });
    expect(await ask("find", { query: "  " })).toMatchObject({ ok: false, error: expect.stringContaining("Pass the text") });
    expect(await ask("open", { path: "../secret" })).toMatchObject({ ok: false, error: expect.stringContaining("not a path inside") });
    expect(await ask("open", { path: "C:/x" })).toMatchObject({ ok: false, error: expect.stringContaining("not a path inside") });
    expect(await ask("open", { path: "a.ts" })).toMatchObject({ ok: false, error: expect.stringContaining("Files is closed") });
    expect(await ask("find", { query: "x" }, "t-09")).toMatchObject({ ok: false, error: expect.stringContaining("t-09 is not open") });
    expect(await ask("find", { query: 3 })).toMatchObject({ ok: false });
  });
});

describe("the manifest", () => {
  it("holds every action as the code describes it", () => {
    const toml = readFileSync(new URL("../orrery.toml", import.meta.url), "utf8").replace(/\r\n/g, "\n");
    expect(toml).toContain(toToml());
    expect(SPECS.every((s) => s.exposed && s.id.startsWith("search."))).toBe(true);
  });
});
