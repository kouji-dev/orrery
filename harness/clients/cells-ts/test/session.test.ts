/** `session.ts`: live changes and setup progress — the same rows `session.rs` draws (its tests use these strings). */

import { describe, expect, it } from "vitest";

import type { TurnView } from "@getorrery/client";
import type { SessionChanges } from "@getorrery/protocol";

import { type Line, plain } from "../src/cells";
import { applySetup, changesLines, emptySetup, gitOutcome, prNumber, setupLines, setupTurnStarted } from "../src/session";

const texts = (ls: Line[]): string[] => ls.map((l) => plain(l).trimEnd());

const two: SessionChanges = {
  changed: [],
  files: [
    { path: "src/a.rs", kind: "modified", add: 2, del: 1 },
    { path: "new.rs", kind: "added", add: 12, del: 0 },
  ],
  totals: { files: 2, add: 14, del: 1 },
};

describe("changes", () => {
  it("lists their files and totals", () => {
    expect(texts(changesLines({ changes: two, machine: "cloud-orrery-1" }, 60, false))).toEqual([
      "± changes · 2 files  +14 −1    streaming from cloud-orrery-1",
      "  M src/a.rs                                           +2 −1",
      "  A new.rs                                               +12",
    ]);
  });

  it("says when nothing changed", () => {
    expect(texts(changesLines({}, 40, false))).toEqual(["± changes  no changes yet"]);
    expect(texts(changesLines({}, 40, true))).toEqual(["[changes] changes  no changes yet"]);
    expect(texts(changesLines({ changes: { changed: [], files: [], totals: { files: 0, add: 0, del: 0 } } }, 40, false))).toEqual([
      "± changes  no changes yet",
    ]);
  });

  it("puts a pushed PR on the head", () => {
    const one: SessionChanges = { changed: [], files: [{ path: "a", kind: "deleted", add: 0, del: 3 }], totals: { files: 1, add: 0, del: 3 } };
    const l = texts(changesLines({ changes: one, machine: "m", git: { pushed: true, pr: 12, url: null } }, 50, false));
    expect(l[0]).toBe("± changes · 1 file  +0 −3          pushed · PR #12");
    expect(l[1]).toBe("  D a                                        +0 −3");
  });

  it("reads the PR off the git tool calls", () => {
    expect(prNumber("https://github.com/o/r/pull/42\n")).toEqual([42, "https://github.com/o/r/pull/42"]);
    expect(prNumber("done")).toBeNull();
    const call = (id: string, name: string, out: string) => ({
      id,
      status: "done" as const,
      kind: {
        t: "stack" as const,
        dir: "column" as const,
        title: name,
        collapsed: false,
        children: [
          { kind: { t: "text" as const, value: "{}", style: "code" as const } },
          { kind: { t: "text" as const, value: out } },
        ],
      },
    });
    const tv = (surfaces: TurnView["surfaces"]): TurnView => ({ id: "t", settled: true, cancelled: false, error: null, prompts: [], surfaces });
    expect(gitOutcome([tv([call("a", "builtin.read", "x")])])).toBeNull();
    expect(gitOutcome([tv([call("a", "git.push", "")])])).toEqual({ pushed: true, pr: null, url: null });
    expect(gitOutcome([tv([call("a", "git.push", ""), call("b", "git.pr", "https://github.com/o/r/pull/7")])])).toEqual({
      pushed: true,
      pr: 7,
      url: "https://github.com/o/r/pull/7",
    });
  });
});

describe("setup", () => {
  it("folds its events and hides on the first turn", () => {
    let s = emptySetup();
    expect(setupLines(s, 60, false)).toEqual([]);
    s = applySetup(s, { phase: "resolving" });
    expect(texts(setupLines(s, 60, false))).toEqual(["● setup resolving the environment"]);
    s = applySetup(s, { phase: "started", image: "orrery/universal", from_cache: true });
    for (let i = 0; i < 5; i++) s = applySetup(s, { phase: "install", line: `line ${i}` });
    expect(texts(setupLines(s, 60, false))).toEqual(["● setup installing", "  ⎿ line 2", "    line 3", "    line 4"]);
    s = applySetup(s, {
      phase: "setup",
      report: { from_cache: false, ok: false, committed: null, steps: [{ dir: ".", cmd: "npm ci", exit_code: 0 }, { dir: ".", cmd: "npm test", exit_code: 1 }] },
    });
    expect(texts(setupLines(s, 60, false))).toEqual(["● setup failed", "  ⎿ ✓ npm ci", "    ✗ npm test · exit 1"]);
    s = applySetup(s, { phase: "ready" });
    s = applySetup(s, { phase: "self-heal", brief: "Setup failed: npm test exited 1.\nmore" });
    const heal = texts(setupLines(s, 60, false));
    expect(heal[0]).toBe("● setup the agent repairs the setup");
    expect(heal.at(-1)).toBe("    Setup failed: npm test exited 1.");
    s = setupTurnStarted(s);
    expect(setupLines(s, 60, false)).toEqual([]);
    s = applySetup(s, { phase: "failed", error: "docker: not running" });
    expect(setupTurnStarted(s)).toBe(s);
    expect(texts(setupLines(s, 60, false))).toEqual(["● setup failed", "  ⎿ ✓ npm ci", "    ✗ npm test · exit 1", "    docker: not running"]);
  });
  it("draws a node diagnosis as one line under the setup row, past the first turn", () => {
    let s = applySetup(emptySetup(), { phase: "setup", report: { ok: true, steps: [{ dir: ".", cmd: "npm ci", exit_code: 0 }] } });
    s = setupTurnStarted(applySetup(s, { phase: "ready" }));
    expect(setupLines(s, 60, false)).toEqual([]);
    s = applySetup(s, { phase: "diagnosis", cause: "oom", level: "error", text: "killed: out of memory (limit 2.00 GiB)", key: "[resources] memory" });
    expect(texts(setupLines(s, 80, false))).toEqual(["● setup node · oom", "  ⎿ killed: out of memory (limit 2.00 GiB)"]);
    s = applySetup(s, { phase: "diagnosis", cause: "disk", level: "warn", text: "disk share 92% used" });
    expect(texts(setupLines(s, 80, false))[0]).toBe("● setup node · disk");
    expect(setupTurnStarted(s).visible).toBe(false);
  });
});
