/**
 * Decision 0005 in Ink: reasoning is one folded line that Ctrl+O opens and
 * closes; Esc stops whatever runs, a consent bar's Esc denies and stops.
 * ^D leaves without cancelling (decision 0028 amends 0005 §4).
 */

import { render } from "ink-testing-library";
import { describe, expect, it } from "vitest";

import type { Frame } from "@getorrery/client";

import { App } from "../src/app.js";
import { thoughtLine } from "../src/turn.js";
import { FakeConnection, settle } from "./fake.js";

const ESC = "\u001B";
const CTRL_O = "\u000F";
const CTRL_D = "\u0004";

function numbered(list: object[]): Frame[] {
  return list.map((f, i) => ({ ...f, seq: i + 1 }) as unknown as Frame);
}

function screen(): object {
  return {
    type: "STATE_SNAPSHOT",
    snapshot: {
      ui: {
        root: "root",
        nodes: {
          root: { type: "layout", mode: "fullscreen", children: ["banner", "thread", "input", "footer"] },
          banner: { type: "banner", name: "Orrery", version: "0.1.0", workspace: "~/w", trusted: true, model: "local · m" },
          thread: { type: "thread" },
          input: { type: "input", placeholder: "Say something", mode: "prompt", commands: [] },
          footer: { type: "footer", children: ["status"] },
          status: { type: "status", state: "idle", title: "ready" },
        },
      },
    },
  };
}

const thought = [
  { type: "RUN_STARTED", threadId: "s", runId: "t1" },
  { type: "REASONING_START", messageId: "r1", timestamp: 1000 },
  { type: "REASONING_MESSAGE_START", messageId: "r1", role: "assistant" },
  { type: "REASONING_MESSAGE_CONTENT", messageId: "r1", delta: "secret plan of the model" },
  { type: "REASONING_MESSAGE_END", messageId: "r1" },
  { type: "REASONING_END", messageId: "r1", timestamp: 4000 },
  { type: "TEXT_MESSAGE_START", messageId: "m1", role: "assistant" },
  { type: "TEXT_MESSAGE_CONTENT", messageId: "m1", delta: "the answer" },
  { type: "TEXT_MESSAGE_END", messageId: "m1" },
  { type: "RUN_FINISHED", threadId: "s", runId: "t1" },
];

describe("reasoning, folded (decision 0005)", () => {
  it("says how long it thought, or how much, and which way it is folded", () => {
    const done = { text: "a\nb", started_ms: 1000, ended_ms: 9000, complete: true };
    expect(thoughtLine(done, false, 0)).toBe("✻ Thought for 8s ▸");
    expect(thoughtLine(done, true, 0)).toBe("✻ Thought for 8s ▾");
    expect(thoughtLine({ ...done, started_ms: 5, ended_ms: 5 }, false, 0)).toBe("✻ Thought (2 lines) ▸");
    expect(thoughtLine({ ...done, complete: false, ended_ms: null }, false, 4000)).toBe("✻ Thinking… 3s ▸");
  });

  it("is one line until Ctrl+O opens it, and a second Ctrl+O folds it", async () => {
    const connection = new FakeConnection(numbered([screen(), ...thought]));
    const ui = render(<App connection={connection} session="s" width={70} height={24} />);
    await settle(30);
    let out = ui.lastFrame() ?? "";
    expect(out).toContain("✻ Thought for 3s ▸");
    expect(out).not.toContain("secret plan");
    expect(out).toContain("the answer");
    // Idle, the footer names the idle keys; ctrl+o joins them while a turn runs.
    expect(out).toContain("? keys");
    ui.stdin.write(CTRL_O);
    await settle(4);
    out = ui.lastFrame() ?? "";
    expect(out).toContain("✻ Thought for 3s ▾");
    expect(out).toContain("secret plan");
    expect(out).not.toMatch(/›\s*o/);
    ui.stdin.write(CTRL_O);
    await settle(4);
    expect(ui.lastFrame()).not.toContain("secret plan");
    connection.close();
    await settle(4);
    ui.unmount();
    ui.cleanup();
  });
});

describe("stopping (decision 0005)", () => {
  it("Esc cancels a run a refused run settled beside", async () => {
    const connection = new FakeConnection(
      numbered([
        screen(),
        { type: "RUN_STARTED", threadId: "s", runId: "real" },
        { type: "RUN_STARTED", threadId: "s", runId: "refused" },
        { type: "RUN_ERROR", message: "a turn is running", code: "turn:flow.busy" },
      ]),
    );
    const ui = render(<App connection={connection} session="s" width={70} height={24} />);
    await settle(20);
    ui.stdin.write(ESC);
    await settle(6);
    expect(connection.of("cancel").map((c) => c.args)).toEqual([["real"]]);
    connection.close();
    await settle(4);
    ui.unmount();
    ui.cleanup();
  });

  // Decision 0028 (amends 0005 §4): quitting is not cancelling. ^D leaves
  // while a run goes on; the host records the run `closed`, and `--continue`
  // carries it on. Esc stays the way to stop it.
  it("^D leaves what runs, without cancelling it", async () => {
    const connection = new FakeConnection(
      numbered([screen(), { type: "RUN_STARTED", threadId: "s", runId: "r" }]),
    );
    const ui = render(<App connection={connection} session="s" width={70} height={24} />);
    await settle(12);
    ui.stdin.write(CTRL_D);
    await settle(4);
    expect(connection.of("cancel")).toEqual([]);
    expect(ui.lastFrame()).not.toMatch(/›\s*d/);
    connection.close();
    await settle(4);
    ui.unmount();
    ui.cleanup();
  });

  it("Esc on a consent bar denies and stops the turn", async () => {
    const connection = new FakeConnection(
      numbered([
        screen(),
        { type: "RUN_STARTED", threadId: "s", runId: "r" },
        {
          type: "CUSTOM",
          name: "orrery.consent.request",
          value: {
            prompt: { id: "p1", subject: { ext: "builtin" }, capabilities: [], reason: "rm -rf target" },
            deadline_ms: 30000,
          },
        },
      ]),
    );
    const ui = render(<App connection={connection} session="s" width={70} height={24} />);
    await settle(16);
    expect(ui.lastFrame()).toContain("rm -rf target");
    ui.stdin.write(ESC);
    await settle(6);
    expect(connection.of("answer").map((c) => c.args)).toEqual([["p1", "deny"]]);
    expect(connection.of("cancel").map((c) => c.args)).toEqual([["r"]]);
    connection.close();
    await settle(4);
    ui.unmount();
    ui.cleanup();
  });
});
