/**
 * The `fullscreen` layout (decision 0002): the host declares the screen, this
 * client draws it from the design's elements (decision 0007), and interaction
 * leaves as commands and node intents.
 */

import { render } from "ink-testing-library";
import { describe, expect, it } from "vitest";

import type { Frame } from "@getorrery/client";

import { App } from "../src/app.js";
import { FakeConnection, settle } from "./fake.js";

const DOWN = "\u001B[B";
const ENTER = "\r";
const PGUP = "\u001B[5~";
const PGDN = "\u001B[6~";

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

function turns(n: number): object[] {
  const out: object[] = [];
  for (let i = 0; i < n; i += 1) {
    out.push(
      { type: "RUN_STARTED", threadId: "s", runId: `turn-${i}` },
      { type: "TEXT_MESSAGE_START", messageId: `m-${i}`, role: "assistant" },
      { type: "TEXT_MESSAGE_CONTENT", messageId: `m-${i}`, delta: `answer ${i}` },
      { type: "TEXT_MESSAGE_END", messageId: `m-${i}` },
      { type: "RUN_FINISHED", threadId: "s", runId: `turn-${i}` },
    );
  }
  return out;
}

async function done(ui: ReturnType<typeof render>, connection: FakeConnection): Promise<void> {
  connection.close();
  await settle(4);
  ui.unmount();
  await settle(2);
  ui.cleanup();
}

describe("the fullscreen layout", () => {
  it("sends a typed command to the host, not to the model", async () => {
    const connection = new FakeConnection(numbered([screen()]));
    const ui = render(<App connection={connection} session="s" width={60} height={24} />);
    await settle(10);
    ui.stdin.write("/model");
    await settle(4);
    ui.stdin.write(ENTER);
    await settle(4);
    expect(connection.of("command").map((c) => c.args)).toEqual([["model", undefined]]);
    expect(connection.of("submit")).toEqual([]);
    await done(ui, connection);
  });

  it("answers a list the host waits on with a node intent", async () => {
    const connection = new FakeConnection(
      numbered([
        screen(),
        {
          type: "STATE_DELTA",
          delta: [
            {
              op: "add",
              path: "/ui/nodes/trust",
              value: {
                type: "list",
                action: "select",
                selected: "no",
                items: [
                  { value: "yes", label: "Trust this folder" },
                  { value: "later", label: "Ask me later", disabled: true },
                  { value: "no", label: "Not now" },
                ],
              },
            },
            { op: "add", path: "/ui/nodes/thread/children", value: ["trust"] },
          ],
        },
      ]),
    );
    const ui = render(<App connection={connection} session="s" width={60} height={24} />);
    await settle(12);
    expect(ui.lastFrame()).toContain("❯ Not now");
    ui.stdin.write(DOWN);
    await settle(4);
    expect(ui.lastFrame()).toContain("❯ Trust this f");
    ui.stdin.write(ENTER);
    await settle(4);
    expect(connection.of("uiIntent").map((c) => c.args)).toEqual([["trust", "select", "yes"]]);
    await done(ui, connection);
  });

  it("draws only the rows in view, and pages back through the rest", async () => {
    const connection = new FakeConnection(numbered([screen(), ...turns(12)]));
    const ui = render(<App connection={connection} session="s" width={60} height={16} />);
    await settle(12 * 6);
    let out = ui.lastFrame() ?? "";
    expect(out.split("\n")).toHaveLength(16);
    expect(out).toContain("answer 11");
    expect(out).not.toContain("answer 7");
    expect(out).not.toContain("orrery");
    // PgUp scrolls back a page, the `↓ end` row under it; PgDn follows again.
    ui.stdin.write(PGUP);
    await settle(4);
    out = ui.lastFrame() ?? "";
    expect(out).not.toContain("answer 11");
    expect(out).toContain("↓ end");
    expect(out).toContain("pgup/pgdn scroll");
    ui.stdin.write(PGDN);
    await settle(4);
    expect(ui.lastFrame()).toContain("answer 11");
    await done(ui, connection);
  });
});

describe("steering a run (decision 0008)", () => {
  it("sends a prompt typed while a steerable run works at once, and draws the steer", async () => {
    const connection = new FakeConnection(
      numbered([
        screen(),
        { type: "RUN_STARTED", threadId: "s", runId: "r" },
        { type: "STATE_DELTA", delta: [{ op: "add", path: "/ui/turns", value: { r: { steerable: true } } }] },
        {
          type: "STATE_DELTA",
          delta: [
            {
              op: "add",
              path: "/surfaces/st-1",
              value: {
                id: "st-1",
                status: "done",
                kind: {
                  t: "custom",
                  kind: "orrery.steer",
                  payload: { text: "use vitest", target: "steer" },
                  fallback: { kind: { t: "text", value: "steer: use vitest" } },
                },
              },
            },
          ],
        },
      ]),
    );
    const ui = render(<App connection={connection} session="s" width={60} height={24} />);
    await settle(12);
    ui.stdin.write("use vitest");
    await settle(4);
    ui.stdin.write(ENTER);
    await settle(4);
    expect(connection.of("submit").map((c) => c.args)).toEqual([["use vitest"]]);
    expect(ui.lastFrame()).toContain("↳ steer: use vitest");
    await done(ui, connection);
  });
});

describe("the tasks list (decision 0027)", () => {
  it("draws the dock's tasks element and sends a stop for x", async () => {
    const doc = screen() as { snapshot: { ui: { nodes: Record<string, unknown> } } };
    const nodes = doc.snapshot.ui.nodes;
    (nodes.root as { children: string[] }).children = ["banner", "thread", "dock", "input", "footer"];
    nodes.dock = { type: "dock", children: ["tasks"] };
    nodes.footer = { type: "footer", children: ["status"], agents: 1 };
    nodes.tasks = {
      type: "element",
      el: "tasks",
      props: { items: [{ id: "t1", kind: "agent", label: "sub-1 · count the crates", state: "running", age: "2s" }], cursor: null },
    };
    const connection = new FakeConnection(numbered([doc]));
    const ui = render(<App connection={connection} session="s" width={80} height={24} />);
    await settle(12);
    const frame = ui.lastFrame() ?? "";
    expect(frame).toContain("Tasks 1");
    expect(frame).toContain("sub-1 · count the crates");
    expect(frame).toContain("1 agent");
    ui.stdin.write("x");
    await settle(4);
    expect(connection.of("command").map((c) => c.args)).toEqual([["tasks", "stop t1"]]);
    await done(ui, connection);
  });

  it("reaches the indicator with ↓, opens the list with enter (decision 0031)", async () => {
    const doc = screen() as { snapshot: { ui: { nodes: Record<string, unknown> } } };
    const nodes = doc.snapshot.ui.nodes;
    (nodes.root as { children: string[] }).children = ["banner", "thread", "dock", "input", "footer"];
    nodes.dock = { type: "dock" };
    nodes.footer = { type: "footer", children: ["status"], agents: 2, tasks: 1 };
    const connection = new FakeConnection(numbered([doc]));
    const ui = render(<App connection={connection} session="s" width={100} height={24} />);
    await settle(12);
    expect(ui.lastFrame() ?? "").toContain("2 agents · 1 background task");
    ui.stdin.write(DOWN);
    await settle(4);
    expect(ui.lastFrame() ?? "").toContain("enter tasks");
    ui.stdin.write(ENTER);
    await settle(4);
    expect(connection.of("uiIntent").map((c) => c.args)).toEqual([["tasks", "open", null]]);
    await done(ui, connection);
  });
});

describe("the composer", () => {
  it("submits a line whose Enter arrived in the same read as the text", async () => {
    const connection = new FakeConnection(numbered([screen()]));
    const ui = render(<App connection={connection} session="s" width={60} height={24} />);
    await settle(10);
    // One read carrying the text and the Enter, as ConPTY delivers it.
    ui.stdin.write("hello\r");
    await settle(4);
    expect(connection.of("submit").map((c) => c.args)).toEqual([["hello"]]);
    ui.stdin.write("/model\r");
    await settle(4);
    expect(connection.of("command").map((c) => c.args)).toEqual([["model", undefined]]);
    await done(ui, connection);
  });
});

describe("the dock (decision 0004)", () => {
  function docked(): object {
    const s = screen() as { snapshot: { ui: { nodes: Record<string, unknown> } } };
    const nodes = s.snapshot.ui.nodes;
    (nodes.root as { children: string[] }).children = ["banner", "thread", "dock", "input", "footer"];
    nodes.dock = { type: "dock" };
    return s;
  }

  const asking = [
    { type: "RUN_STARTED", threadId: "s", runId: "flow-1" },
    {
      type: "STATE_DELTA",
      delta: [
        {
          op: "replace",
          path: "/surfaces/ask-1",
          value: {
            id: "ask-1",
            status: "pending",
            kind: {
              t: "stack",
              dir: "column",
              title: "Set up gemini · step 2 of 3",
              collapsed: false,
              children: [
                {
                  kind: {
                    t: "form",
                    submit: "Save",
                    fields: [{ name: "apiKey", label: "Gemini API key", kind: { t: "secret" }, required: true }],
                  },
                },
              ],
            },
          },
        },
      ],
    },
    {
      type: "STATE_DELTA",
      delta: [
        {
          op: "replace",
          path: "/ui/nodes/input",
          value: {
            type: "input",
            mode: "secret",
            commands: [],
            placeholder: "type the value",
            label: "Gemini API key",
            hint: "paste the key · enter to save · esc back",
          },
        },
      ],
    },
  ];

  for (const width of [80, 40]) {
    it(`draws a flow's question above the input, under its title, at ${width} columns`, async () => {
      const connection = new FakeConnection(numbered([docked(), ...asking]));
      const ui = render(<App connection={connection} session="s" width={width} height={24} />);
      await settle(16);
      const lines = (ui.lastFrame() ?? "").split("\n");
      const at = (text: string): number => lines.findIndex((l) => l.includes(text));
      const header = at("Set up gemini");
      const input = at("Gemini API key ›");
      const hint = at("paste the key");
      // One field is answered in the input, which carries its label: the
      // dock only says what is being set up.
      expect(header, lines.join("\n")).toBeGreaterThanOrEqual(0);
      expect(input, lines.join("\n")).toBeGreaterThan(header);
      // The input's box closes under the field, then the host's hint.
      expect(hint).toBe(input + 2);
      expect(lines.filter((l) => l.includes("Gemini API key"))).toHaveLength(1);
      expect(lines).toHaveLength(24);
      for (const line of lines) expect([...line].length).toBeLessThanOrEqual(width);
      await done(ui, connection);
    });
  }

  it("types a secret as dots, the last four shown", async () => {
    const connection = new FakeConnection(numbered([docked(), ...asking]));
    const ui = render(<App connection={connection} session="s" width={60} height={24} />);
    await settle(16);
    ui.stdin.write("sk-123456");
    await settle(4);
    const out = ui.lastFrame() ?? "";
    expect(out).toContain("•••••3456");
    expect(out).not.toContain("sk-12");
    ui.stdin.write(ENTER);
    await settle(4);
    expect(connection.of("intent").map((c) => c.args)).toEqual([["ask-1", { apiKey: "sk-123456" }]]);
    await done(ui, connection);
  });

  it("closes an answered question into one line of the thread", async () => {
    const answered = {
      type: "STATE_DELTA",
      delta: [
        {
          op: "replace",
          path: "/surfaces/ask-1",
          value: { id: "ask-1", status: "done", kind: { t: "text", value: "✓ Gemini API key: ••••••" } },
        },
        {
          op: "replace",
          path: "/ui/nodes/input",
          value: { type: "input", mode: "prompt", commands: [], placeholder: "Say something" },
        },
      ],
    };
    const connection = new FakeConnection(numbered([docked(), ...asking, answered]));
    const ui = render(<App connection={connection} session="s" width={60} height={24} />);
    await settle(20);
    const out = ui.lastFrame() ?? "";
    expect(out).toContain("✓ Gemini API key");
    expect(out).not.toContain("Set up gemini");
    expect(out).not.toContain("paste the key");
    expect(out).toMatch(/›\s+Say something/);
    await done(ui, connection);
  });
});
