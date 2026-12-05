import { afterEach, describe, expect, it } from "vitest";
import { createDouble, fail, refuse, type Double } from "@getorrery/app/testing";
import { addTicket, deleteTicket, editTicket, fileOf, ICON, loadBacklog, moveTicket, parseBacklog, promptOf, serialize, startAgent, step, titleProblem, type Ticket } from "../views/backlog";

const F = "C:/p/shop";
const FILE = "C:/p/shop/.orrery/backlog.json";
const T = (o: Partial<Ticket>): Ticket => ({ id: "a", title: "Fix login", notes: "", state: "todo", created: 1, updated: 1, ...o });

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

  it("adds to the file read again, making .orrery when the first write fails", async () => {
    app = createDouble({ answers: { [`read ${FILE}`]: serialize([T({})]), [`write ${FILE}`]: fail("could not write: os error 3; check its folder exists") } }).install();
    let n = 0;
    const realWrite = app.bridge.writeTextFile;
    app.bridge.writeTextFile = async (p, t) => (n++ === 0 ? realWrite(p, t) : { ok: true, value: null });
    const r = await addTicket(F, " Add search ", "", 5);
    expect(r.ok && r.tickets.map((t) => [t.title, t.state, t.created])).toEqual([["Fix login", "todo", 1], ["Add search", "todo", 5]]);
    expect(app.calls.filter((c) => c.fn === "run").map((c) => c.args)).toEqual([["fs.mkdir", ["C:/p/shop/.orrery"]]]);
  });

  it("edits, moves and deletes by id, keeping the others", async () => {
    app = createDouble({ answers: { [`read ${FILE}`]: serialize([T({}), T({ id: "b", title: "Other" })]) } }).install();
    const e = await editTicket(F, "a", "Fix login page", "notes", 9);
    expect(e.ok && e.tickets[0]).toMatchObject({ title: "Fix login page", notes: "notes", updated: 9 });
    const m = await moveTicket(F, "a", "done", 10);
    expect(m.ok && m.tickets.map((t) => t.state)).toEqual(["done", "todo"]);
    const d = await deleteTicket(F, "a");
    expect(d.ok && d.tickets.map((t) => t.id)).toEqual(["b"]);
    expect(JSON.parse(app.writes.at(-1)!.text).tickets.map((t: Ticket) => t.id)).toEqual(["b"]);
  });

  it("starts an agent: the text to the clipboard, New agent in the folder, the ticket to doing", async () => {
    app = createDouble({ answers: { [`read ${FILE}`]: serialize([T({ notes: "500" })]) } }).install();
    expect(await startAgent(F, T({ notes: "500" }))).toEqual({ ok: true, copied: true });
    expect(app.calls.filter((c) => c.fn === "run").map((c) => c.args)).toEqual([
      ["clipboard", ["Fix login\n\n500"]],
      ["agent.new", [F]],
    ]);
    expect(JSON.parse(app.writes[0].text).tickets[0].state).toBe("doing");
  });

  it("says how to start by hand when New agent does not open", async () => {
    app = createDouble({ answers: { "run agent.new": fail("no such command") } }).install();
    expect(await startAgent(F, T({}))).toMatchObject({ ok: false, fix: expect.stringContaining(F) });
    expect(app.writes).toEqual([]);
  });
});
