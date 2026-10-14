/**
 * The person's read / commit / push on a harness session's node (decision
 * 0051), from Agent mode: the request each action sends, the refusal each
 * code maps to, and the dialogs that carry them. A fake control path; no
 * node, no network.
 */

import { provideZonelessChangeDetection, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { ControlError } from "@orrery/client";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { BRIDGE } from "../data-source/bridge";
import { HARNESS_BACKEND, type HarnessBackend } from "../harness-chat/harness-backend";
import { HarnessChatService } from "../harness-chat/harness-chat.service";
import type { ChatTabTarget } from "../models";
import { CommitDialogComponent, PushDialogComponent } from "../workspace/git/git-dialogs";
import type { HarnessChange, HarnessWorkspaceOps } from "./harness-workspace-ops";
import { HarnessWorkspaceService, failureCode, workspaceFailure } from "./harness-workspace.service";

const bridge = { invoke: async () => [], on: async () => () => undefined } as never;
const LOCAL: ChatTabTarget = { via: "local", address: "s1" };

describe("workspace requests on the local node", () => {
  let sent: Record<string, unknown>[];
  let reply: (req: Record<string, unknown>) => unknown;
  let svc: HarnessWorkspaceService;

  beforeEach(() => {
    sent = [];
    reply = () => null;
    const backend = {
      control: async (_b: string, _t: string | null, body: unknown) => {
        sent.push(body as Record<string, unknown>);
        return reply(body as Record<string, unknown>);
      },
      nodeStatus: async () => null,
    } as unknown as HarnessBackend;
    TestBed.configureTestingModule({ providers: [provideZonelessChangeDetection(), { provide: HARNESS_BACKEND, useValue: backend }, { provide: BRIDGE, useValue: bridge }] });
    TestBed.inject(HarnessChatService).node.set({ http: "http://127.0.0.1:1", token: null, fingerprint: "", pid: 1, version: "x", workspace: "w", started: false });
    svc = TestBed.inject(HarnessWorkspaceService);
  });
  afterEach(() => TestBed.resetTestingModule());

  it("read sends workspace.read with the session and path, and returns the text", async () => {
    reply = () => ({ path: "src/a.ts", text: "export {};\n", bytes: 10 });
    expect(await svc.read(LOCAL, "src/a.ts")).toBe("export {};\n");
    expect(sent[0]).toMatchObject({ t: "workspace.read", session: "s1", path: "src/a.ts" });
    expect(typeof sent[0]!["id"]).toBe("string");
  });

  it("commit sends the message, and `paths` only when given", async () => {
    reply = () => ({ sha: "abc1234def" });
    expect(await svc.commit(LOCAL, "fix it")).toBe("abc1234def");
    expect(sent[0]).toMatchObject({ t: "workspace.commit", session: "s1", message: "fix it" });
    expect("paths" in sent[0]!).toBe(false);
    await svc.commit(LOCAL, "fix it", ["a.ts", "b.ts"]);
    expect(sent[1]!["paths"]).toEqual(["a.ts", "b.ts"]);
  });

  it("push returns the remote's refusal as ok:false with its words", async () => {
    reply = () => ({ ok: false, output: "! [rejected] main -> main (non-fast-forward)" });
    expect(await svc.push(LOCAL)).toEqual({ ok: false, output: "! [rejected] main -> main (non-fast-forward)" });
    expect(sent[0]).toMatchObject({ t: "workspace.push", session: "s1" });
  });

  it.each([
    ["no_remote", "git remote add origin"],
    ["nothing_to_commit", "Change a file first"],
    ["too_large", "1 MiB"],
    ["binary", "binary"],
    ["outside_workspace", "outside the session's workspace"],
    ["no_identity", "user.email"],
  ])("a %s refusal says what to do", async (code, fix) => {
    reply = () => {
      throw new ControlError("raw node words", code);
    };
    const err = await svc.push(LOCAL).catch((e: unknown) => e as Error);
    expect(err.message).toContain(fix);
    expect((err as { code?: string }).code).toBe(code);
  });

  it("finds the code in the IPC's text when the error carries none", () => {
    expect(failureCode(new Error('POST /control: 400 {"code":"too_large","message":"x"}'))).toBe("too_large");
    expect(failureCode(new Error("POST /control: 400 no_remote: the repository has none"))).toBe("no_remote");
    expect(failureCode(new Error("POST /control: 422 too_large: the file is over 1 MiB (no_remote)"))).toBe("too_large");
    expect(workspaceFailure(new Error("POST /control: 500 disk on fire")).message).toBe("disk on fire");
  });

  it("says so when the local node is not running", async () => {
    TestBed.inject(HarnessChatService).node.set(null);
    await expect(svc.read(LOCAL, "a")).rejects.toThrow(/node is not running/);
  });
});

function ops(over: Partial<HarnessWorkspaceOps> = {}): HarnessWorkspaceOps & { commits: [string, string[] | undefined][] } {
  const commits: [string, string[] | undefined][] = [];
  const changes = signal<readonly HarnessChange[]>([
    { path: "a.ts", state: "M", add: 1, del: 0 },
    { path: "b.ts", state: "A", add: 4, del: 0 },
  ]);
  return {
    name: "s1",
    branch: "orrery/s1",
    workspace: "repo",
    changes,
    read: async () => "",
    commit: async (m, p) => {
      commits.push([m, p]);
      return "abcdef0123";
    },
    push: async () => ({ ok: true, output: "done" }),
    commits,
    ...over,
  };
}

const tick = () => new Promise((r) => setTimeout(r));

describe("Commit and Push dialogs for a harness session", () => {
  beforeEach(() => TestBed.configureTestingModule({ providers: [provideZonelessChangeDetection(), { provide: BRIDGE, useValue: bridge }] }));
  afterEach(() => TestBed.resetTestingModule());

  it("commit lists the live changes, sends the checked ones, and Ctrl+Enter commits", async () => {
    const o = ops();
    const c = make(CommitDialogComponent);
    c.i.bindHarness(o);
    c.i.msg.set("add b");
    expect(c.i.files().map((f) => f.path)).toEqual(["a.ts", "b.ts"]);
    expect(c.i.head()?.title).toBe("Commit on orrery/s1");
    c.i.toggle("a.ts");
    c.i.onKey(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true }));
    await tick();
    expect(o.commits).toEqual([["add b", ["b.ts"]]]);
  });

  it("commit sends no `paths` when every file is checked, and stays open with the refusal otherwise", async () => {
    const o = ops({ commit: async () => Promise.reject(new Error("Nothing to commit: the workspace is clean. Change a file first.")) });
    const c = make(CommitDialogComponent);
    c.i.bindHarness(o);
    c.i.msg.set("x");
    c.i.commit();
    expect(c.i.busy()).toBe(true);
    await tick();
    expect(c.i.busy()).toBe(false);
    expect(c.i.error()).toContain("Change a file first");

    const ok = ops();
    const d = make(CommitDialogComponent);
    d.i.bindHarness(ok);
    d.i.msg.set("all");
    d.i.commit();
    await tick();
    expect(ok.commits).toEqual([["all", undefined]]);
  });

  it("commit cannot go with no message or no file checked", () => {
    const c = make(CommitDialogComponent);
    c.i.bindHarness(ops());
    expect(c.i.bad()).toBe(true);
    c.i.msg.set("m");
    expect(c.i.bad()).toBe(false);
    c.i.toggle("a.ts");
    c.i.toggle("b.ts");
    expect(c.i.bad()).toBe(true);
  });

  it("push shows git's output; a refused push stays open to retry", async () => {
    let ok = false;
    const o = ops({ push: async () => (ok ? { ok: true, output: "To origin\n main -> main" } : { ok: false, output: "! [rejected] non-fast-forward" }) });
    const c = make(PushDialogComponent);
    c.i.bindHarness(o);
    expect(c.i.head()?.title).toBe("Push orrery/s1");
    c.i.push();
    expect(c.i.busy()).toBe(true);
    await tick();
    expect(c.i.refused()).toBe(true);
    expect(c.i.pushed()).toBe(false);
    expect(c.i.log()).toContain("rejected");
    ok = true;
    c.i.push();
    await tick();
    expect(c.i.pushed()).toBe(true);
    expect(c.i.log()).toContain("main -> main");
  });

  it("push shows a mapped error when the node refuses", async () => {
    const o = ops({ push: async () => Promise.reject(new Error("The repository has no remote to push to. Add one with `git remote add origin <url>` on that machine.")) });
    const c = make(PushDialogComponent);
    c.i.bindHarness(o);
    c.i.push();
    await tick();
    expect(c.i.error()).toContain("git remote add origin");
    expect(c.i.pushed()).toBe(false);
  });
});

/** The component's class, built without drawing it (the logic is under test, not the shell). */
function make<T>(type: new () => T): { i: T } {
  return { i: TestBed.runInInjectionContext(() => new type()) };
}
