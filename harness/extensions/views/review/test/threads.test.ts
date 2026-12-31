// Review in an app that keeps the comments (decision 0217): its queue is only the way in, and a thread is found in the
// file read whole.
import { afterEach, expect, it, vi } from "vitest";
import { threads, type Agent, type Mark } from "@getorrery/app";
import { createDouble, execOk, type Double } from "@getorrery/app/testing";
import { addPlaceComment, LIST_ARGS, loadList, loadNewPatch, loadPatches, loadWhole, newFileArgs, patchArgs, putAgent, QUEUE, readQueue, restoreQueue, saveQueue, setLineComment, sideText, spotsOf, UNTRACKED_ARGS, wholeArgs } from "../views/review";

const agent: Agent = { id: "t1", name: "docs", command: "claude", args: [], cwd: "/p", machine: "local", state: "running" };
const kept = putAgent({}, agent, [{ path: "a.ts", header: "L:new:0", where: "line 1", text: "why" }], "");
const start = (stored = {}) =>
  createDouble({ stored, state: { agents: [agent], focused: agent, desk: { folders: [], tabs: [], panes: [], sessions: [{ id: "docs", sessionId: "s-docs", name: "docs", dir: "/p", machine: "local", running: true }] } } }).install();
let app: Double | undefined;
afterEach(() => (vi.restoreAllMocks(), app?.uninstall()));

it("a queued comment is kept at once, for the app to move; its count is not published", () => {
  app = start();
  saveQueue(kept);
  expect(app.calls.map((c) => [c.fn, c.args[0]])).toEqual([["setShared", QUEUE], ["setStored", QUEUE]]);
});

it("the_same_words_queued_twice_keep_two_times", async () => {
  app = start();
  let now = 1000;
  vi.spyOn(Date, "now").mockImplementation(() => now);
  const queue = () => {
    saveQueue(putAgent(readQueue(), agent, addPlaceComment(readQueue().t1?.comments ?? [], "a.ts", "line 1", "why"), ""));
    return readQueue().t1.comments.map((c) => c.at);
  };
  expect(queue()).toEqual([1000]);
  // Still queued (a second press): the same comment, its time kept.
  now = 2000;
  expect(queue()).toEqual([1000]);
  // The app took it; the same words again are a new comment.
  await app.bridge.setStored(QUEUE, {});
  restoreQueue();
  expect(queue()).toEqual([2000]);
  // One kept by an older Review has no time, and is left as it is.
  expect(addPlaceComment(kept.t1.comments, "a.ts", "", "all of it").map((c) => c.at)).toEqual([undefined, 2000]);
  // A comment on a line has its time too.
  const file = { path: "a.ts", head: [], hunks: [], binary: false };
  expect(setLineComment([], file, "new", 0, "why")[0].at).toBe(2000);
});

it("asks for the threads when something was kept, and drops from its copy what the app moved", async () => {
  app = start({ [QUEUE]: kept });
  const of = vi.spyOn(threads, "of");
  expect(restoreQueue()).toBe(true);
  expect(of).toHaveBeenCalled();
  expect(Object.keys(readQueue())).toEqual(["t1"]);
  // The app took them: the copy is empty, so the next comment does not save them again.
  await app.bridge.setStored(QUEUE, {});
  expect(restoreQueue()).toBe(true);
  expect(readQueue()).toEqual({});
  of.mockClear();
  expect(restoreQueue()).toBe(false);
  expect(of).not.toHaveBeenCalled();
});

it("a session in a subfolder: new and changed files are named and read from the repository's top, as Files names them", async () => {
  const added = ["diff --git a/shop/new.ts b/shop/new.ts", "new file mode 100644", "--- /dev/null", "+++ b/shop/new.ts", "@@ -0,0 +1,2 @@", "+one();", "+total(cart);", ""].join("\n");
  app = start();
  const answers: Record<string, string> = {
    [LIST_ARGS.join(" ")]: "1\t0\tshop/a.ts\0",
    [UNTRACKED_ARGS.join(" ")]: "shop/new.ts\n",
    [newFileArgs("shop/new.ts").join(" ")]: added,
    [patchArgs(["shop/a.ts"]).join(" ")]: added.replaceAll("new.ts", "a.ts"),
  };
  for (const [args, out] of Object.entries(answers)) app.answers[`exec git ${args}`] = execOk(out);
  app.answers["exec git rev-parse --show-toplevel"] = execOk("/repo\n");
  const list = await loadList("/repo/shop");
  const files = list.ok ? list.files : [];
  expect(files.map((f) => [f.path, !!f.isNew])).toEqual([["shop/a.ts", false], ["shop/new.ts", true]]);
  const fresh = await loadNewPatch("/repo/shop", files[1].path);
  expect(fresh.ok && fresh.files.map((f) => f.path)).toEqual(["shop/new.ts"]);
  const changed = await loadPatches("/repo/shop", [files[0].path]);
  expect(changed.ok && changed.files.map((f) => f.path)).toEqual(["shop/a.ts"]);
  const whole = (await loadWhole("/repo/shop", files[1]))!;
  expect(threads.place(whole.path, sideText(whole, "new"), [2, 2])).toMatchObject({ file: "shop/new.ts", lines: [2, 2], quote: "total(cart);" });
  // The top is asked once, in the session's folder; every read runs there.
  const at = app.calls.filter((c) => c.fn === "exec").map((c) => (c.args[2] as { cwd: string }).cwd);
  expect(at).toEqual(["/repo/shop", ...at.slice(1).map(() => "/repo")]);
});

it("reads a file whole in one git call, and finds each side's threads in its own text", async () => {
  const patch = ["diff --git a/a.ts b/a.ts", "--- a/a.ts", "+++ b/a.ts", "@@ -1,4 +1,4 @@", " one();", "-old(cart);", "+total(cart);", " two();", " three();", ""].join("\n");
  app = start();
  app.answers[`exec git ${wholeArgs(["a.ts"]).join(" ")}`] = execOk(patch);
  const whole = (await loadWhole("/p", { path: "a.ts", added: 1, deleted: 1, binary: false }))!;
  expect(sideText(whole, "old")).toBe("one();\nold(cart);\ntwo();\nthree();");
  expect(sideText(whole, "new")).toBe("one();\ntotal(cart);\ntwo();\nthree();");
  const mark = (thread: string, side: "new" | "old", text: string, line: number): Mark => ({ thread, place: threads.place("a.ts", text, [line, line], side), state: "open", comments: 1, toSend: 0, by: { kind: "person", label: "You", face: "YO", tone: 0 } });
  const marks = [mark("n", "new", "zero();\none();\ntotal(cart);\ntwo();", 3), mark("o", "old", sideText(whole, "old"), 2), mark("gone", "new", "nowhere(now);", 1)];
  expect(spotsOf(marks, (s) => sideText(whole, s), threads.find)).toEqual([
    { id: "n", side: "new", line: 1, at: { lines: [2, 2], as: "moved" } },
    { id: "o", side: "old", line: 1, at: { lines: [2, 2], as: "same" } },
  ]);
});
