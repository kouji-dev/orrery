import { readFileSync } from "node:fs";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { threads, type Agent, type DeskState, type Mark } from "../src/index";
import { createDouble, refuse, type Double } from "../src/testing";

const agent = (id: string, name: string, cwd: string): Agent => ({ id, name, command: "claude", args: [], cwd, machine: "local", state: "running" });
const API = agent("t-01", "api", "/shop");
const WEB = agent("t-02", "web", "/site");
const DESK: DeskState = {
  folders: [],
  tabs: [],
  panes: [],
  sessions: [
    { id: "api", sessionId: "s-api", name: "api", dir: "/shop", machine: "local", running: true },
    { id: "web", sessionId: "s-web", name: "web", dir: "/site", machine: "local", running: true },
  ],
};
const mark = (thread: string): Mark => ({ thread, place: { file: "a.ts", lines: [1, 1] }, state: "open", comments: 1, toSend: 1, by: { kind: "person", label: "You", face: "YO", tone: 0 } });

let app: Double;
beforeEach(() => {
  app = createDouble({ state: { desk: DESK, agents: [API, WEB], focused: API, threads: { "s-api": [mark("a")], "s-web": [mark("w")] } } }).install();
});
afterEach(() => app.uninstall());

const asks = () => app.calls.filter((c) => c.fn === "threadsAsk").map((c) => c.args);

describe("threads", () => {
  it("of_and_write_name_the_session_the_view_shows", async () => {
    app.setState({ focused: WEB });
    expect(threads.of().map((m) => m.thread)).toEqual(["w"]);
    // Nothing focused (the person pressed in this view): still the session it shows.
    app.setState({ focused: undefined });
    expect(threads.of().map((m) => m.thread)).toEqual(["w"]);
    await threads.write({ file: "a.ts", lines: [2, 2] }, { pagePosition: { x: 12, y: 40 } });
    await threads.open("w");
    expect(asks()).toEqual([
      ["write", { place: { file: "a.ts", lines: [2, 2] }, at: { x: 12, y: 40 }, session: "s-web" }],
      ["open", { thread: "w", session: "s-web" }],
    ]);
    expect(threads.of().length).toBe(2);
    app.setState({ focused: API });
    expect(threads.of().map((m) => m.thread)).toEqual(["a"]);
  });

  it("takes a session by its lasting id or by its terminal's", () => {
    expect(threads.of("s-web").map((m) => m.thread)).toEqual(["w"]);
    expect(threads.of("t-02").map((m) => m.thread)).toEqual(["w"]);
    expect(threads.of("s-gone")).toEqual([]);
  });

  it("a stopped session in front is found by its tab's id, which no agent has", async () => {
    app.setState({ agents: [WEB], focused: { ...API, id: "session:api", state: "exited" } });
    expect(threads.of("session:api").map((m) => m.thread)).toEqual(["a"]);
    await threads.write({ file: "a.ts", lines: [2, 2] }, { x: 1, y: 2 }, "session:api");
    expect(asks()[0][1]).toMatchObject({ session: "s-api" });
    expect(threads.of("t-02").map((m) => m.thread)).toEqual(["w"]);
  });

  it("with no session, lists nothing and refuses with the fix", async () => {
    app.setState({ desk: { ...DESK, sessions: [] } });
    expect(threads.of()).toEqual([]);
    for (const r of [await threads.write({}), await threads.open()]) expect(r).toMatchObject({ ok: false, refused: { fix: expect.stringContaining("open a session") } });
    expect(asks()).toEqual([]);
  });

  it("never sends `view`, answers null for a closed box, and hands a refusal back", async () => {
    app.answers["threads.write"] = null;
    expect(await threads.write({ view: "board", at: "T-1", label: "Ticket 1" })).toEqual({ ok: true, value: null });
    expect(asks()[0][1]).toMatchObject({ place: { at: "T-1", label: "Ticket 1" } });
    expect((asks()[0][1] as { place: object }).place).not.toHaveProperty("view");
    app.answers["threads.write"] = refuse("the view does not have the keys", "press in the view first");
    expect(await threads.write({})).toMatchObject({ ok: false, refused: { fix: "press in the view first" } });
    expect(threads.of().length).toBe(1);
  });

  it("the example on a ticket: its circle comes from its own place, resolved ones left out", async () => {
    const ticket = { id: "T-12", title: "Refund fails", body: "Say why a refund failed" };
    const place = { at: ticket.id, label: `Ticket ${ticket.id} · ${ticket.title}`, quote: ticket.body };
    const mine = () => threads.of().filter((m) => "at" in m.place && m.place.at === ticket.id && m.state === "open");
    expect(mine()).toEqual([]);
    expect(await threads.write(place, { x: 4, y: 8 })).toEqual({ ok: true, value: { thread: "thread-2" } });
    expect(mine().map((m) => [m.thread, m.comments, m.by.kind])).toEqual([["thread-2", 1, "person"]]);
  });

  it("place and find take a line from a text to the next one", () => {
    const place = threads.place("a.ts", "one()\ntwo()\nthree()", [2, 2]);
    expect(threads.find(place, "zero()\none()\ntwo()\nthree()")).toEqual({ lines: [3, 3], as: "moved" });
  });

  it("picture_names_the_session_and_answers_what_the_app_says", async () => {
    const picture = { id: "abcdefgh234567ab", src: "data:image/png;base64,AA==", width: 4, height: 2, file: "a.png", kept: false, session: "s-api" };
    app.answers["threads.picture /shop/a.png"] = picture;
    expect(await threads.picture("/shop/a.png", "t-01")).toEqual({ ok: true, value: picture });
    app.answers["threads.picture /shop/b.png"] = refuse("the picture is over 5 MB", "save it smaller");
    expect(await threads.picture("/shop/b.png")).toMatchObject({ ok: false, refused: { fix: "save it smaller" } });
    // With no session open the app decides: a copy of its own says its session by its path.
    app.setState({ desk: { ...DESK, sessions: [] } });
    await threads.picture("/home/a.png");
    expect(asks()).toEqual([
      ["picture", { path: "/shop/a.png", session: "s-api" }],
      ["picture", { path: "/shop/b.png", session: "s-api" }],
      ["picture", { path: "/home/a.png" }],
    ]);
  });

  it("the package and the app find places with the same code", () => {
    const at = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8").replace(/\r\n/g, "\n");
    expect(at("../src/places.ts")).toBe(at("../../app/ui/sdk/places.ts"));
  });
});
