// A comment on a ticket, in an app that keeps the comments (decision 0217) and in one before it, which has no `threads`.
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Agent, Mark } from "@getorrery/app";
import { createDouble, type Double } from "@getorrery/app/testing";
import type { Ticket } from "../views/backlog";

const agent: Agent = { id: "t-01", name: "api", command: "claude", args: [], cwd: "/p/shop", machine: "local", state: "running" };
const desk = { folders: [], tabs: [], panes: [], sessions: [{ id: "api", sessionId: "s-api", name: "api", dir: "/p/shop", machine: "local", running: true }] };
const ticket: Ticket = { id: "k7", title: "Fix login", notes: "Done when the redirect keeps the query.", state: "todo", tags: [], created: 1, updated: 1 };
const mark = (thread: string, at: string, state: Mark["state"] = "open"): Mark => ({ thread, state, place: { at, label: "Ticket · Fix login" }, comments: 1, toSend: 0, by: { kind: "person", label: "You", face: "YO", tone: 0 } });
let app: Double;
beforeEach(() => {
  vi.resetModules();
  app = createDouble({ state: { agents: [agent], focused: agent, desk } }).install();
});
afterEach(() => {
  vi.doUnmock("@getorrery/app");
  app.uninstall();
});

it("a_ticket_comment_names_the_ticket_and_quotes_its_notes", async () => {
  const { commentOn } = await import("../views/comment");
  await commentOn(ticket, { x: 40, y: 60 }, "t-01");
  // Without notes there is nothing to quote; the place still names the ticket.
  await commentOn({ ...ticket, notes: "" }, undefined, "t-01");
  const asked = app.calls.filter((c) => c.fn === "threadsAsk").map((c) => c.args);
  expect(asked[0]).toEqual(["write", { place: { at: "k7", label: "Ticket · Fix login", quote: "Done when the redirect keeps the query." }, at: { x: 40, y: 60 }, session: "s-api" }]);
  expect(asked[1]).toMatchObject(["write", { place: { at: "k7", label: "Ticket · Fix login" } }]);
  expect(asked[1][1]).not.toHaveProperty("place.quote");
});

it("a_stopped_session_in_front_takes_a_comment_and_shows_it", async () => {
  app.setState({ agents: [], focused: { ...agent, id: "session:api", state: "exited" } });
  const { commentOn, threadsOn } = await import("../views/comment");
  await commentOn(ticket, { x: 40, y: 60 }, "session:api");
  expect(app.calls.find((c) => c.fn === "threadsAsk")!.args[1]).toMatchObject({ session: "s-api" });
  expect(threadsOn(ticket, "session:api")).toHaveLength(1);
});

it("a_ticket_shows_its_open_threads", async () => {
  app.setState({ threads: { "s-api": [mark("a", "k7"), mark("b", "k7", "resolved"), mark("c", "k8"), { ...mark("d", "k7"), place: { file: "k7", lines: [1, 1], side: "new", quote: "x" } }] } });
  const { threadsOn } = await import("../views/comment");
  expect(threadsOn(ticket, "t-01").map((m) => m.thread)).toEqual(["a"]);
});

it("an_older_app_shows_no_comment_button", async () => {
  vi.doMock("@getorrery/app", async (real) => ({ ...(await real<typeof import("@getorrery/app")>()), threads: undefined }));
  const { commentOn, threads, threadsOn } = await import("../views/comment");
  // The page draws the button only when `threads` is there.
  expect(threads).toBeUndefined();
  expect(threadsOn(ticket, "t-01")).toEqual([]);
  await commentOn(ticket);
  expect(app.calls).toEqual([]);
});
