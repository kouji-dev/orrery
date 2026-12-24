import { afterEach, describe, expect, it } from "vitest";
import {
  agents,
  call,
  command,
  exec,
  focused,
  listDir,
  notify,
  openTab,
  openUrl,
  processes,
  readTextFile,
  run,
  setShared,
  shared,
  watch,
  writeTextFile,
} from "../src/index";
import { createDouble, execOk, fail, noProcesses, refuse, type Double } from "../src/testing";
import * as sdk from "../src/index";

let app: Double | undefined;
afterEach(() => app?.uninstall());

describe("without a bridge", () => {
  it("says where it runs and how to test", () => {
    expect(() => agents()).toThrow(/Orrery Desktop.*createDouble\(\)\.install\(\)/s);
  });
});

describe("the double", () => {
  it("answers exec from the table and records the call", async () => {
    app = createDouble({ answers: { "exec git status --porcelain=v1 -z": execOk(" M a.ts\0") } }).install();
    const r = await exec("git", ["status", "--porcelain=v1", "-z"], { cwd: "/p" });
    expect(r).toEqual({ ok: true, value: { code: 0, stdout: " M a.ts\0", stderr: "", truncated: false } });
    expect(app.calls).toEqual([{ fn: "exec", args: ["git", ["status", "--porcelain=v1", "-z"], { cwd: "/p" }] }]);
  });

  it("names the missing key instead of answering", async () => {
    app = createDouble().install();
    const r = await exec("gh", ["run", "list"]);
    expect(r.ok).toBe(false);
    expect(r).toMatchObject({ error: expect.stringContaining("`exec gh run list`") });
  });

  it("simulates a refusal and an error as values", async () => {
    app = createDouble({
      answers: {
        "exec gh run list": refuse("`ci-board` may not run `gh`", "add \"gh\" to [requires] spawn"),
        "read /p/a.txt": fail("not connected", "offline"),
      },
    }).install();
    expect(await exec("gh", ["run", "list"])).toEqual({
      ok: false,
      refused: { why: "`ci-board` may not run `gh`", fix: "add \"gh\" to [requires] spawn" },
    });
    expect(await readTextFile("/p/a.txt")).toEqual({ ok: false, error: "not connected", code: "offline" });
  });

  it("answers reads, lists and calls; writes default to ok and are kept", async () => {
    app = createDouble({
      answers: {
        "read /p/a.txt": "hello",
        "list /p": [{ name: "a.txt", kind: "file", size: 5 }],
        "call summary": { files: 1 },
      },
    }).install();
    expect(await readTextFile("/p/a.txt")).toEqual({ ok: true, value: "hello" });
    expect(await listDir("/p")).toEqual({ ok: true, value: [{ name: "a.txt", kind: "file", size: 5 }] });
    expect(await call("summary")).toEqual({ ok: true, value: { files: 1 } });
    expect(await writeTextFile("/p/b.txt", "x")).toEqual({ ok: true, value: null });
    expect(app.writes).toEqual([{ path: "/p/b.txt", text: "x" }]);
    app.answers["write /p/c.txt"] = refuse("no write", "add it to [requires] write");
    expect((await writeTextFile("/p/c.txt", "y")).ok).toBe(false);
    expect(app.writes).toHaveLength(1);
  });

  it("fires a watch for a change under its path, and stops after unwatch", async () => {
    app = createDouble().install();
    const seen: string[] = [];
    const r = await watch("/p", (p) => seen.push(p));
    if (!r.ok) throw new Error("watch refused");
    app.change("/p/src/a.ts");
    app.change("/other/a.ts");
    app.change("/pp/a.ts");
    expect(seen).toEqual(["/p/src/a.ts"]);
    expect(app.watching()).toEqual(["/p"]);
    r.value();
    app.change("/p/b.ts");
    expect(seen).toHaveLength(1);
    expect(app.watching()).toEqual([]);
  });

  it("refuses a watch from the table and keeps none", async () => {
    app = createDouble({ answers: { "watch /p": refuse("no read", "add it to [requires] read") } }).install();
    expect((await watch("/p", () => {})).ok).toBe(false);
    expect(app.watching()).toEqual([]);
  });

  it("holds state, shared values, notices and commands", async () => {
    const agent = {
      id: "t-01",
      name: "claude · shop",
      command: "claude",
      args: [],
      cwd: "/p/shop",
      machine: "local",
      state: "running" as const,
    };
    app = createDouble({ state: { agents: [agent], focused: agent } }).install();
    expect(focused()?.cwd).toBe("/p/shop");
    setShared("count", 2);
    expect(shared<number>("count")).toBe(2);
    notify("staged a.ts");
    expect(app.notices).toEqual(["staged a.ts"]);

    let got: string[] = [];
    const remove = command("refresh", (args) => {
      got = args;
    });
    expect(await app.runCommand("refresh", ["now"])).toBe(true);
    expect(got).toEqual(["now"]);
    remove();
    expect(await app.runCommand("refresh")).toBe(false);

    expect(await run("tab.new", ["claude"])).toEqual({ ok: true, value: null });
    expect(await openTab("board")).toEqual({ ok: true, value: { tab: "tab-board" } });
    app.setState({ focused: undefined });
    expect(focused()).toBeUndefined();
  });
});

describe("processes()", () => {
  it("answers empty by default, then what the test sets, refusals included", async () => {
    app = createDouble().install();
    expect(await processes()).toEqual({ ok: true, value: noProcesses() });
    const set = { ...noProcesses(), extensions: [{ name: "lsp", pid: 18344, cpu: 0.3, memory: 92274688 }] };
    app.setProcesses(set);
    expect(await processes()).toEqual({ ok: true, value: set });
    app.setProcesses(refuse("no", 'add read = ["processes"] under [requires]'));
    const r = await processes();
    expect(r.ok).toBe(false);
    expect(app.calls).toContainEqual({ fn: "run", args: ["processes", []] });
  });
});

describe("openUrl()", () => {
  it("answers ok by default, records the address, and passes a refusal on", async () => {
    app = createDouble().install();
    expect(await openUrl("https://getorrery.dev")).toEqual({ ok: true, value: undefined });
    expect(app.calls).toContainEqual({ fn: "openUrl", args: ["https://getorrery.dev"] });
    app.answers["openUrl file:///x"] = refuse("only http, https and mailto links open", "pass an address that starts with https://");
    const r = await openUrl("file:///x");
    expect(r.ok === false && "refused" in r && r.refused?.why).toBe("only http, https and mailto links open");
  });
});

describe("described commands (decision 0186)", () => {
  const comment = {
    id: "review.comment",
    title: "Comment on a line",
    description: "Adds a review comment on one line.",
    input: { path: "string", line: { type: "number" }, note: { type: "string", optional: true } },
    returns: { id: "string" },
  } as const;

  it("runs the handler with the input and the caller, and resolves to its result", async () => {
    app = createDouble().install();
    let seen: unknown[] = [];
    command(comment, (input, caller) => {
      seen = [input, caller];
      return { id: "c1" };
    });
    expect(app.calls).toContainEqual({ fn: "command", args: ["review.comment", comment] });
    expect(await run("review.comment", { path: "a.ts", line: 3 })).toEqual({ ok: true, value: { id: "c1" } });
    expect(seen).toEqual([{ path: "a.ts", line: 3 }, { kind: "extension" }]);
    expect(await app.runAction("review.comment", { path: "a.ts", line: 4 }, { kind: "agent", session: "s1" })).toEqual({
      ok: true,
      value: { id: "c1" },
    });
    expect(seen[1]).toEqual({ kind: "agent", session: "s1" });
  });

  it("refuses an input that does not fit, naming the field, and runs nothing", async () => {
    app = createDouble().install();
    let ran = false;
    command(comment, () => void (ran = true));
    const r = await run("review.comment", { path: "a.ts", line: "3" });
    expect(r.ok === false && "refused" in r && r.refused.why).toBe("`review.comment`: its input `line` wants a number, not string");
    const missing = await run("review.comment", { path: "a.ts" });
    expect(missing.ok === false && "refused" in missing && missing.refused.why).toContain("`line` wants a number, and it is missing");
    expect(ran).toBe(false);
  });

  it("leaves the undescribed form as it was", async () => {
    app = createDouble().install();
    let got: string[] = [];
    command("review.clear", (args) => void (got = args));
    expect(await app.runCommand("review.clear", ["all"])).toBe(true);
    expect(got).toEqual(["all"]);
    expect(await run("review.clear", ["all"])).toEqual({ ok: true, value: null });
  });
});

describe("kept values, closing a popup, the worktree folder (UX audit 2026-12-17 B19, B26, B9)", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());

  it("stored reads what a previous run kept; setStored keeps, null removes, a refusal keeps nothing", async () => {
    app = createDouble({ stored: { queue: [1] } }).install();
    expect(sdk.stored("queue")).toEqual([1]);
    expect(await sdk.setStored("queue", [1, 2])).toEqual({ ok: true, value: undefined });
    expect(sdk.stored("queue")).toEqual([1, 2]);
    app.answers["setStored big"] = refuse("over the 64 KB an extension keeps", "Store less");
    expect(await sdk.setStored("big", "x")).toMatchObject({ ok: false, refused: { fix: "Store less" } });
    expect(sdk.stored("big")).toBeUndefined();
    await sdk.setStored("queue", null);
    expect(sdk.stored("queue")).toBeUndefined();
  });

  it("closeSelf answers ok, or the refusal the table holds", async () => {
    app = createDouble().install();
    expect((await sdk.closeSelf()).ok).toBe(true);
    app.answers.closeSelf = refuse("this view is not the popup open now", "call it from a popup");
    expect(await sdk.closeSelf()).toMatchObject({ ok: false });
  });

  it("worktreePath answers from the table, else an error naming the key", async () => {
    app = createDouble({ answers: { "worktreePath C:/p/shop fix/x": "C:/p/shop-worktrees/fix-x" } }).install();
    expect(await sdk.worktreePath("C:/p/shop", "fix/x")).toEqual({ ok: true, value: "C:/p/shop-worktrees/fix-x" });
    expect(await sdk.worktreePath("C:/p/shop", "y")).toMatchObject({ ok: false, error: expect.stringContaining("worktreePath C:/p/shop y") });
  });
});

describe("feedback asks: a notice's action, the button's state, Markdown images", () => {
  let d: Double;
  afterEach(() => d?.uninstall());

  it("a notice's action stays in the view: pressed, run is called once and its result answered", async () => {
    d = createDouble().install();
    let ran = 0;
    sdk.notify("Deleted note", { action: { label: "Undo", run: () => (ran++, "Note restored") } });
    expect(d.calls.at(-1)).toEqual({ fn: "notify", args: ["Deleted note", { action: "Undo" }] });
    expect(await d.pressAction()).toEqual({ value: "Note restored" });
    expect(await d.pressAction()).toBe(false);
    expect(ran).toBe(1);
    sdk.notify("Saved");
    expect(await d.pressAction()).toBe(false);
  });

  it("desk.self.status is recorded in order, a refusal from the table answered", async () => {
    d = createDouble().install();
    expect((await sdk.desk.self.status({ loading: true })).ok).toBe(true);
    expect((await sdk.desk.self.status({ count: 3 })).ok).toBe(true);
    expect(d.statuses).toEqual([{ loading: true }, { count: 3 }]);
    d.answers.status = refuse("status takes one field", "pass { count: n }");
    expect(await sdk.desk.self.status(null)).toMatchObject({ ok: false });
    expect(d.statuses).toHaveLength(2);
  });

  it("mdImages: a web URL as it is, a relative file through readImage, an unknown scheme nothing", async () => {
    d = createDouble({ answers: { "image C:\\p\\docs\\img.png": "data:image/png;base64,AA" } }).install();
    const load = sdk.mdImages("C:\\p\\docs\\README.md");
    expect(await load("https://x.dev/a.png")).toBe("https://x.dev/a.png");
    expect(await load("./img.png")).toBe("data:image/png;base64,AA");
    expect(await load("ftp://x/a.png")).toBeUndefined();
    expect(sdk.imageAt("../a.png", "/r/docs/x.md")).toEqual({ path: "/r/a.png" });
  });
});
