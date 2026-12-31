// A comment on a file, in an app that keeps the comments (decision 0217) and in one before it, which has no `threads`.
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Agent, Mark } from "@getorrery/app";
import { createDouble, execOk, type Double } from "@getorrery/app/testing";

const agent: Agent = { id: "t-01", name: "api", command: "claude", args: [], cwd: "C:\\p\\shop", machine: "local", state: "running" };
const desk = { folders: [], tabs: [], panes: [], sessions: [{ id: "api", sessionId: "s-api", name: "api", dir: "C:\\p\\shop", machine: "local", running: true }] };
const file = { path: "C:\\p\\shop\\src\\cart.ts", root: "C:\\p\\shop" };
const TEXT = "one();\r\ntotal(cart);\r\ntwo();\r\n";
let app: Double;
beforeEach(() => {
  vi.resetModules();
  app = createDouble({ state: { agents: [agent], focused: agent, desk } }).install();
});
afterEach(() => {
  vi.doUnmock("@getorrery/app");
  app.uninstall();
});

it("opens the app's box on the lines, for the session in the file's folder, and finds the thread again", async () => {
  // The session runs in a folder of a larger repository: the file is named from its top, as Review and Changes do.
  app.answers["exec git rev-parse --show-prefix"] = execOk("shop/src/\n");
  const { session, spotsIn, threadFile, threads, threadsAt, write } = await import("../views/review");
  await write(threads!, { ...file, start: 2, end: 2 }, TEXT, session(file)!, { x: 40, y: 60 });
  const call = app.calls.find((c) => c.fn === "threadsAsk")!;
  expect(call.args).toEqual(["write", { place: { file: "shop/src/cart.ts", lines: [2, 2], side: "new", quote: "total(cart);", before: "one();", after: "two();\n" }, at: { x: 40, y: 60 }, session: "s-api" }]);
  expect(spotsIn(threadsAt(file), await threadFile(file), () => `zero();\n${TEXT}`).map((s) => s.at)).toEqual([{ lines: [3, 3], as: "moved" }]);
  // No thread on the file: its text is not read.
  const text = vi.fn(() => TEXT);
  expect(spotsIn(threadsAt(file), "shop/src/other.ts", text)).toEqual([]);
  expect(text).not.toHaveBeenCalled();
});

it("a_stopped_session_in_front_takes_a_comment_and_shows_it", async () => {
  app.setState({ agents: [], focused: { ...agent, id: "session:api", state: "exited" } });
  const { session, threads, threadsAt, write } = await import("../views/review");
  expect(session(file)).toBe("session:api");
  await write(threads!, { ...file, start: 2, end: 2 }, TEXT, session(file)!, { x: 40, y: 60 });
  expect(app.calls.find((c) => c.fn === "threadsAsk")!.args[1]).toMatchObject({ session: "s-api" });
  expect(threadsAt(file)).toHaveLength(1);
});

it("leaves resolved threads and the old side to the app's list", async () => {
  const mark = (thread: string, state: Mark["state"], side: "new" | "old"): Mark => ({ thread, state, place: { file: "src/cart.ts", lines: [2, 2], side, quote: "total(cart);" }, comments: 1, toSend: 0, by: { kind: "person", label: "You", face: "YO", tone: 0 } });
  app.setState({ threads: { "s-api": [mark("a", "open", "new"), mark("b", "resolved", "new"), mark("c", "open", "old")] } });
  const { spotsIn, threadFile, threadsAt } = await import("../views/review");
  // No repository: from the session's folder.
  app.answers["exec git rev-parse --show-prefix"] = { code: 128, stdout: "", stderr: "fatal: not a git repository", truncated: false };
  expect(await threadFile(file)).toBe("src/cart.ts");
  expect(spotsIn(threadsAt(file), "src/cart.ts", () => TEXT).map((s) => s.of.thread)).toEqual(["a"]);
});

it("loads in an app with no threads, and puts the comment into Review's queue there", async () => {
  vi.doMock("@getorrery/app", async (real) => ({ ...(await real<typeof import("@getorrery/app")>()), threads: undefined }));
  const { queueInReview, threads, threadsAt } = await import("../views/review");
  expect(threads).toBeUndefined();
  expect(await queueInReview({ ...file, start: 2, end: 3 }, "Say why")).toBe("added");
  expect(app.calls.filter((c) => c.fn === "run").map((c) => c.args)).toEqual([["review.comment", ["t-01", "src/cart.ts", "lines 2-3", "Say why"]]]);
  expect(threadsAt(file)).toEqual([]);
});
