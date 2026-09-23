/**
 * The `fullscreen` layout (decision 0002): the host declares the screen, this
 * client draws it, and interaction leaves as commands and node intents.
 */

import { render } from "ink-testing-library";
import { describe, expect, it } from "vitest";

import type { Frame } from "@orrery/client";

import { App } from "../src/app.js";
import { FakeConnection, settle } from "./fake.js";

const DOWN = "\u001B[B";
const ENTER = "\r";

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
    connection.close();
    await settle(4);
    ui.unmount();
    await settle(2);
    ui.cleanup();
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
    expect(ui.lastFrame()).toContain("› Not now");
    ui.stdin.write(DOWN);
    await settle(4);
    expect(ui.lastFrame()).toContain("› Trust this folder");
    ui.stdin.write(ENTER);
    await settle(4);
    expect(connection.of("uiIntent").map((c) => c.args)).toEqual([["trust", "select", "yes"]]);
    connection.close();
    await settle(4);
    ui.unmount();
    await settle(2);
    ui.cleanup();
  });

  it("renders only the newest window, and pages back through the rest", async () => {
    const connection = new FakeConnection(numbered([screen(), ...turns(12)]));
    const ui = render(
      <App connection={connection} session="s" width={60} height={40} window={4} />,
    );
    await settle(12 * 6);
    let out = ui.lastFrame() ?? "";
    expect(out).toContain("answer 11");
    expect(out).toContain("answer 8");
    expect(out).not.toContain("answer 7");
    expect(out).not.toContain("◆ Orrery");
    // PgUp moves the window back; PgDn follows again.
    ui.stdin.write("\u001B[5~");
    await settle(4);
    out = ui.lastFrame() ?? "";
    expect(out).toContain("answer 3");
    expect(out).not.toContain("answer 11");
    expect(out).toContain("more below");
    ui.stdin.write("\u001B[6~");
    await settle(4);
    expect(ui.lastFrame()).toContain("answer 11");
    connection.close();
    await settle(4);
    ui.unmount();
    await settle(2);
    ui.cleanup();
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
    connection.close();
    await settle(4);
    ui.unmount();
  });
});
