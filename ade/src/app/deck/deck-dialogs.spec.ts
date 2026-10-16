/** Agent mode's dialogs (T00): what Open a file lists, what Commit drafts and counts. */

import { provideZonelessChangeDetection, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { draftMessage, fileCount } from "../workspace/git/git-dialogs";
import { BRIDGE } from "../data-source/bridge";
import type { HarnessWorkspaceOps } from "./harness-workspace-ops";
import { OpenFileDialogComponent, browseRows } from "./open-file-dialog.component";

describe("Open a file", () => {
  it("lists every file, changed ones with their letter, the rest none; the filter narrows", () => {
    const paths = ["README.md", "src/a.ts", "src/b.ts"];
    const changed = new Map([["src/a.ts", "M"]]);
    expect(browseRows(paths, changed, "").rows).toEqual([
      { path: "README.md", status: "" },
      { path: "src/a.ts", status: "M" },
      { path: "src/b.ts", status: "" },
    ]);
    expect(browseRows(paths, changed, " SRC/B ").rows.map((r) => r.path)).toEqual(["src/b.ts"]);
    expect(browseRows(paths, changed, "nothing")).toEqual({ rows: [], more: 0 });
  });

  it("draws at most 400 rows and says how many more", () => {
    const paths = Array.from({ length: 450 }, (_, i) => `f${i}.ts`);
    const r = browseRows(paths, new Map(), "");
    expect(r.rows).toHaveLength(400);
    expect(r.more).toBe(50);
  });
});

describe("Commit", () => {
  it("drafts the message from the agent's task, as T00 does", () => {
    expect(draftMessage({ name: "stripe-retry", task: "Add exponential-backoff retry to Stripe webhook handler" })).toBe(
      "stripe-retry: add exponential-backoff retry to Stripe webhook handler",
    );
    expect(draftMessage({ name: "x", task: "  " })).toBe("x: wip");
  });

  it("counts the checked files", () => {
    expect(fileCount(2, 3)).toBe("2 of 3 files");
    expect(fileCount(1, 1)).toBe("1 of 1 file");
  });
});

const bridge = { invoke: async () => [], on: async () => () => undefined } as never;

describe("Open a file of a harness session", () => {
  beforeEach(() => TestBed.configureTestingModule({ providers: [provideZonelessChangeDetection(), { provide: BRIDGE, useValue: bridge }] }));
  afterEach(() => TestBed.resetTestingModule());

  const ops = (read: (p: string) => Promise<string>): HarnessWorkspaceOps => ({
    name: "s1",
    branch: null,
    workspace: "repo",
    changes: signal([{ path: "a.ts", state: "M" as const, add: 1, del: 0 }]),
    read,
    commit: async () => "",
    push: async () => ({ ok: true, output: "" }),
  });
  const flush = () => new Promise((r) => setTimeout(r));

  it("lists the live changes, reads the first through the node, and shows its text", async () => {
    const asked: string[] = [];
    const c = make(OpenFileDialogComponent);
    c.i.bind({ agentId: "", name: "s1", project: "repo", worktree: "repo", path: null, harness: ops(async (p) => (asked.push(p), "hello")) });
    TestBed.tick();
    await flush();
    expect(c.i.list().rows).toEqual([{ path: "a.ts", status: "M" }]);
    expect(asked).toEqual(["a.ts"]);
    expect(c.i.text()).toBe("hello");
    expect(c.i.before()).toBeNull();
  });

  it("a typed path opens on Enter; a refusal (binary, too large) is shown, not a spinner", async () => {
    const c = make(OpenFileDialogComponent);
    c.i.bind({ agentId: "", name: "s1", project: "repo", worktree: "repo", path: null, harness: ops(async () => Promise.reject(new Error("That file is over 1 MiB, too large to open here."))) });
    c.i.q.set(" big.bin ");
    (c.i as unknown as { openTyped(): void }).openTyped();
    TestBed.tick();
    await flush();
    expect(c.i.sel()).toBe("big.bin");
    expect(c.i.failed()).toBe(true);
    expect(c.i.failMsg()).toContain("1 MiB");
  });
});

function make<T>(type: new () => T): { i: T } {
  return { i: TestBed.runInInjectionContext(() => new type()) };
}
