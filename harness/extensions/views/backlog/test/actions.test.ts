// The actions an agent runs with `orrery command run backlog.<id>` (audit B24): each against the test double (the
// file answered from a table), as the app calls it, with the asking session's id; one refusal per kind of mistake;
// and the manifest's `[action.<id>]` tables equal the descriptors in code.
import { readFileSync } from "node:fs";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createDouble, type Double } from "@getorrery/app/testing";
import type { Agent } from "@getorrery/app";
import { registerActions, SPECS, toToml } from "../views/actions";
import { serialize, type Ticket } from "../views/backlog";

vi.mock("@getorrery/app/ui", () => ({ cleanup: () => {} }));

const agent = (id: string, cwd: string): Agent => ({ id, name: id, command: "claude", args: [], cwd, machine: "local", state: "running" });
const T = (o: Partial<Ticket>): Ticket => ({ id: "a", title: "Fix login", notes: "", state: "todo", tags: [], created: 1, updated: 1, ...o });
const FILE = "/agent/.orrery/backlog.json";

describe("Backlog actions", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  // The asking terminal is t-02 in /agent; the focused one is t-01 in /focus.
  const start = (tickets: Ticket[] = [T({}), T({ id: "b", title: "Docs", state: "doing", tags: ["docs"] })]) => {
    app = createDouble({ answers: { [`read ${FILE}`]: serialize(tickets), [`read /focus/.orrery/backlog.json`]: serialize([]) }, state: { agents: [agent("t-01", "/focus"), agent("t-02", "/agent")], focused: agent("t-01", "/focus") } }).install();
    registerActions();
    return app;
  };
  const ask = (id: string, input: Record<string, unknown> = {}, session = "t-02") =>
    app!.runAction(`backlog.${id}`, input, { kind: "agent", ...(session ? { session } : {}) });
  const saved = () => JSON.parse(app!.writes.at(-1)!.text).tickets as Ticket[];

  it("list: every ticket of the asking session's folder, or one state's", async () => {
    start();
    expect(await ask("list")).toMatchObject({ ok: true, value: { tickets: [{ id: "a", state: "todo" }, { id: "b", state: "doing", tags: ["docs"] }] } });
    expect(await ask("list", { state: "doing" })).toMatchObject({ ok: true, value: { tickets: [{ id: "b" }] } });
  });

  it("without a session it reads the focused one's folder", async () => {
    start();
    expect(await ask("list", {}, "")).toEqual({ ok: true, value: { tickets: [] } });
  });

  it("add: a ticket to do with its tags, its id answered", async () => {
    start();
    const r = await ask("add", { title: " Ship it ", notes: "today", tags: ["UI"] });
    expect(r.ok).toBe(true);
    const added = saved().at(-1)!;
    expect(added).toMatchObject({ title: "Ship it", notes: "today", state: "todo", tags: ["ui"] });
    expect((r as { value: { id: string } }).value.id).toBe(added.id);
  });

  it("edit and move change the ticket named, and leave the rest", async () => {
    start();
    expect(await ask("edit", { id: "a", notes: "500 on submit" })).toEqual({ ok: true, value: { id: "a" } });
    expect(saved()[0]).toMatchObject({ title: "Fix login", notes: "500 on submit" });
    expect(await ask("move", { id: "a", state: "done" })).toEqual({ ok: true, value: { id: "a", state: "done" } });
    expect(saved().map((t) => t.state)).toEqual(["done", "doing"]);
  });

  it("refuses an unknown ticket, a bad state, an empty title and bad tags, writing nothing", async () => {
    start();
    expect(await ask("move", { id: "zz", state: "done" })).toMatchObject({ ok: false, error: expect.stringContaining("backlog.list") });
    expect(await ask("move", { id: "a", state: "later" })).toMatchObject({ ok: false, error: expect.stringContaining("todo, doing or done") });
    expect(await ask("add", { title: "  " })).toMatchObject({ ok: false, error: expect.stringContaining("title") });
    expect(await ask("add", { title: "x", tags: [1] })).toMatchObject({ ok: false });
    expect(app!.writes).toEqual([]);
  });

  it("says which session is missing", async () => {
    start();
    expect(await ask("list", {}, "t-99")).toMatchObject({ ok: false, error: expect.stringContaining("t-99") });
  });
});

describe("the manifest", () => {
  it("holds every action as the code describes it", () => {
    const toml = readFileSync(new URL("../orrery.toml", import.meta.url), "utf8").replace(/\r\n/g, "\n");
    expect(toml).toContain(toToml());
    expect(SPECS.every((s) => s.exposed && s.id.startsWith("backlog."))).toBe(true);
  });
});
