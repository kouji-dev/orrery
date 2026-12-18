import { afterEach, describe, expect, it } from "vitest";
import { createDouble, fail, refuse, type Double } from "@getorrery/app/testing";
import { addTicket, sendLabel, byTags, copyPrompt, deleteTicket, editTicket, fileOf, ICON, loadBacklog, moveTicket, parseBacklog, promptOf, serialize, startAgent, startNew, step, tagCounts, takeTags, titleProblem, withTags, type Ticket } from "../views/backlog";
import type { Agent } from "@getorrery/app";

const F = "C:/p/shop";
const FILE = "C:/p/shop/.orrery/backlog.json";
const T = (o: Partial<Ticket>): Ticket => ({ id: "a", title: "Fix login", notes: "", state: "todo", tags: [], created: 1, updated: 1, ...o });

describe("the icon", () => {
  it("is the board's Backlog icon, one the design set draws", () => {
    expect(ICON).toBe("check-circle");
  });
});

describe("the file", () => {
  it("sits in the workspace's .orrery folder, whatever its slashes", () => {
    expect(fileOf(F)).toBe(FILE);
    expect(fileOf("C:\\p\\shop\\")).toBe("C:\\p\\shop\\.orrery\\backlog.json");
  });

  it("reads tickets, fills missing fields and drops one without a title", () => {
    const t = parseBacklog(JSON.stringify({ tickets: [{ id: "x", title: "A", state: "doing" }, { title: "B", state: "weird", notes: 3 }, { title: " " }, null] }));
    expect(t.map((x) => [x.title, x.state, x.notes])).toEqual([["A", "doing", ""], ["B", "todo", ""]]);
    expect(parseBacklog("{}")).toEqual([]);
    expect(parseBacklog(serialize([T({})]))).toEqual([T({})]);
  });

  it("moves between states one step at a time and words a ticket as a prompt", () => {
    expect([step("todo", 1), step("doing", 1), step("done", 1), step("todo", -1)]).toEqual(["doing", "done", undefined, undefined]);
    expect(promptOf(T({ notes: "Users get a 500." }))).toBe("Fix login\n\nUsers get a 500.");
    expect(promptOf(T({}))).toBe("Fix login");
    expect(titleProblem(" ")).toBeDefined();
  });
});

describe("tags", () => {
  it("reads an old file without tags as none, cleans bad ones, keeps fields it does not know", () => {
    const [old, tagged] = parseBacklog(JSON.stringify({ tickets: [{ id: "o", title: "Old" }, { id: "n", title: "New", tags: [" UI ", "ui", 3, "", "x".repeat(25), "Bug"], due: "friday" }] }));
    expect(old.tags).toEqual([]);
    expect(tagged.tags).toEqual(["ui", "bug"]);
    expect((tagged as Ticket & { due: string }).due).toBe("friday");
    expect(JSON.parse(serialize([tagged])).tickets[0].due).toBe("friday");
  });

  it("keeps at most 8, each at most 24 characters, lowercase, unique", () => {
    expect(withTags([], ["A", " a ", "#b", "", " "])).toEqual(["a", "b"]);
    expect(withTags([], Array.from({ length: 10 }, (_, i) => `t${i}`))).toHaveLength(8);
    expect(withTags([], ["x".repeat(24), "y".repeat(25)])).toEqual(["x".repeat(24)]);
  });

  it("adds what is before a comma while typing, everything on enter, and says why one was not added", () => {
    expect(takeTags(["ui"], "Bug, api")).toEqual({ tags: ["ui", "bug"], rest: " api" });
    expect(takeTags(["ui"], "api", true)).toEqual({ tags: ["ui", "api"], rest: "" });
    expect(takeTags([], "no comma yet")).toEqual({ tags: [], rest: "no comma yet" });
    expect(takeTags([], `${"z".repeat(30)},`).problem).toContain("longer than 24");
    expect(takeTags(Array.from({ length: 8 }, (_, i) => `t${i}`), "more", true).problem).toContain("at most 8");
    expect(takeTags(["ui"], "ui,").problem).toBeUndefined();
  });

  it("counts tags and filters by any of the pressed ones; none pressed shows all", () => {
    const ts = [T({ id: "1", tags: ["ui", "bug"] }), T({ id: "2", tags: ["api"] }), T({ id: "3" })];
    expect(tagCounts(ts)).toEqual([{ tag: "api", count: 1 }, { tag: "bug", count: 1 }, { tag: "ui", count: 1 }]);
    expect(byTags(ts, []).map((t) => t.id)).toEqual(["1", "2", "3"]);
    expect(byTags(ts, ["bug", "api"]).map((t) => t.id)).toEqual(["1", "2"]);
    expect(byTags(ts, ["nope"])).toEqual([]);
  });
});

describe("with the double", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());

  it("starts empty when there is no file, and says a broken one with the fix", async () => {
    app = createDouble({ answers: { [`read ${FILE}`]: fail("could not read: The system cannot find the file specified. (os error 2); check it exists") } }).install();
    expect(await loadBacklog(F)).toEqual({ ok: true, tickets: [] });
    app.answers[`read ${FILE}`] = "{ nope";
    expect(await loadBacklog(F)).toMatchObject({ ok: false, fix: "Fix or delete the file, then press r." });
    app.answers[`read ${FILE}`] = refuse("`backlog` may not read it", "add it to [requires] read");
    expect(await loadBacklog(F)).toMatchObject({ ok: false, why: "`backlog` may not read it" });
  });

  it("reads the node's code `missing` as an empty list, whatever the words; another code is a problem", async () => {
    app = createDouble({ answers: { [`read ${FILE}`]: fail("could not read: gone", "missing") } }).install();
    expect(await loadBacklog(F)).toEqual({ ok: true, tickets: [] });
    app.answers[`read ${FILE}`] = fail("could not read: not found in the cache", "too_large");
    expect(await loadBacklog(F)).toMatchObject({ ok: false, why: "could not read: not found in the cache" });
  });

  it("adds to the file read again, making .orrery when the first write fails", async () => {
    app = createDouble({ answers: { [`read ${FILE}`]: serialize([T({})]), [`write ${FILE}`]: fail("could not write: os error 3; check its folder exists") } }).install();
    let n = 0;
    const realWrite = app.bridge.writeTextFile;
    app.bridge.writeTextFile = async (p, t) => (n++ === 0 ? realWrite(p, t) : { ok: true, value: null });
    const r = await addTicket(F, " Add search ", "", [" UI ", "ui"], 5);
    expect(r.ok && r.tickets.map((t) => [t.title, t.state, t.tags, t.created])).toEqual([["Fix login", "todo", [], 1], ["Add search", "todo", ["ui"], 5]]);
    expect(app.calls.filter((c) => c.fn === "run").map((c) => c.args)).toEqual([["fs.mkdir", ["C:/p/shop/.orrery"]]]);
  });

  it("edits, moves and deletes by id, keeping the others", async () => {
    app = createDouble({ answers: { [`read ${FILE}`]: serialize([T({}), T({ id: "b", title: "Other" })]) } }).install();
    const e = await editTicket(F, "a", { title: " Fix login page ", notes: "notes", tags: ["Bug", "bug"] }, 9);
    expect(e.ok && e.tickets[0]).toMatchObject({ title: "Fix login page", notes: "notes", tags: ["bug"], state: "todo", updated: 9 });
    const m = await moveTicket(F, "a", "done", 10);
    expect(m.ok && m.tickets.map((t) => t.state)).toEqual(["done", "todo"]);
    const d = await deleteTicket(F, "a");
    expect(d.ok && d.tickets.map((t) => t.id)).toEqual(["b"]);
    expect(JSON.parse(app.writes.at(-1)!.text).tickets.map((t: Ticket) => t.id)).toEqual(["b"]);
  });

  const A = (o: Partial<Agent> = {}): Agent => ({ id: "t-01", name: "claude · shop", command: "claude", args: [], cwd: F, machine: "local", state: "running", ...o });
  const runs = () => app!.calls.filter((c) => c.fn === "run").map((c) => c.args);

  it("sends the ticket to the session and moves it to doing once accepted", async () => {
    app = createDouble({ answers: { [`read ${FILE}`]: serialize([T({ notes: "500" })]) } }).install();
    expect(await startAgent(F, T({ notes: "500" }), A())).toEqual({ ok: true, to: "claude · shop" });
    expect(runs()).toEqual([["agent.send", ["t-01", "Fix login\n\n500"]]]);
    expect(JSON.parse(app.writes[0].text).tickets[0].state).toBe("doing");
  });

  it("keeps the ticket in to do when the person declines or the send fails", async () => {
    app = createDouble({ answers: { "run agent.send": refuse("The person declined.", "Ask again.") } }).install();
    expect(await startAgent(F, T({}), A())).toEqual({ ok: false, why: "The person declined.", fix: "Ask again." });
    expect(app.writes).toEqual([]);
    app.uninstall();
    app = createDouble({ answers: { "run agent.send": fail("pipe closed") } }).install();
    expect(await startAgent(F, T({}), A())).toMatchObject({ ok: false, why: expect.stringContaining("pipe closed"), fix: expect.stringContaining("Copy prompt") });
    expect(app.writes).toEqual([]);
  });

  it("sends nothing with no session, a stopped one or a plain shell, and says what to do", async () => {
    app = createDouble().install();
    expect(await startAgent(F, T({}), undefined)).toMatchObject({ ok: false, why: "No session to send the ticket to.", fix: expect.stringContaining(F) });
    expect(await startAgent(F, T({}), A({ state: "exited" }))).toMatchObject({ ok: false, why: expect.stringContaining("stopped") });
    expect(await startAgent(F, T({}), A({ run: null }))).toMatchObject({ ok: false, why: expect.stringContaining("plain shell") });
    expect(runs()).toEqual([]);
    expect(app.writes).toEqual([]);
  });

  it("starts in a new session with the ticket as New session's first prompt when the app takes one (audit B10)", async () => {
    app = createDouble({ answers: { [`read ${FILE}`]: serialize([T({ notes: "500" })]), "run shell.can": true } }).install();
    expect(await startNew(F, T({ notes: "500" }))).toEqual({ ok: true, copied: false, seeded: true });
    expect(runs()).toEqual([["shell.can", ["agent.new.prompt"]], ["agent.new", [F, "Fix login\n\n500"]]]);
    expect(JSON.parse(app.writes[0].text).tickets[0].state).toBe("doing");
  });

  it("an older app (shell.can refused or not true): the folder alone, the text to the clipboard, the ticket to doing", async () => {
    app = createDouble({ answers: { [`read ${FILE}`]: serialize([T({ notes: "500" })]), "run shell.can": fail("shell.can is not a command") } }).install();
    expect(await startNew(F, T({ notes: "500" }))).toEqual({ ok: true, copied: true, seeded: false });
    expect(runs()).toEqual([["shell.can", ["agent.new.prompt"]], ["clipboard", ["Fix login\n\n500"]], ["agent.new", [F]]]);
    expect(JSON.parse(app.writes[0].text).tickets[0].state).toBe("doing");
  });

  it("opens New agent even when the copy fails, and says how to start by hand when New agent does not open", async () => {
    app = createDouble({ answers: { [`read ${FILE}`]: serialize([T({})]), "run clipboard": fail("no clipboard") } }).install();
    expect(await startNew(F, T({}))).toEqual({ ok: true, copied: false, seeded: false });
    expect(runs().map(([n]) => n)).toEqual(["shell.can", "clipboard", "agent.new"]);
    app.uninstall();
    app = createDouble({ answers: { "run agent.new": fail("no such command") } }).install();
    expect(await startNew(F, T({}))).toMatchObject({ ok: false, fix: expect.stringContaining(F) });
    expect(app.writes).toEqual([]);
  });

  it("copies the prompt on request", async () => {
    app = createDouble().install();
    expect(await copyPrompt(T({ notes: "500" }))).toBe(true);
    expect(runs()).toEqual([["clipboard", ["Fix login\n\n500"]]]);
  });
});

describe("the send button names its session (audit B23)", () => {
  it("says which existing session the ticket is typed into", () => {
    expect(sendLabel({ name: "claude · shop" })).toBe("Send to claude · shop");
    expect(sendLabel(undefined)).toBe("Send to the session");
  });
});
