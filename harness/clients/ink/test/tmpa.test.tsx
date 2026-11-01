import { appendFileSync } from "node:fs";

import { render } from "ink-testing-library";
import { describe, expect, it } from "vitest";

import type { Frame } from "@getorrery/client";

import { App } from "../src/app.js";
import { FakeConnection, settle } from "./fake.js";

const LOG = (s: string): void => appendFileSync("C:/Users/narut/AppData/Local/Temp/claude/inklog.txt", `${s}\n`);
const CTRL_O = "\u000F";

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
  { type: "RUN_FINISHED", threadId: "s", runId: "t1" },
];

describe("bisect", () => {
  it("one", async () => {
    const connection = new FakeConnection(numbered([screen(), ...thought]));
    const ui = render(<App connection={connection} session="s" width={70} height={24} />);
    await settle(30);
    LOG("a");
    ui.stdin.write(CTRL_O);
    await settle(4);
    LOG("b");
    expect(ui.lastFrame()).toContain("secret plan");
    connection.close();
    await settle(4);
    LOG("c");
    ui.unmount();
    LOG("d");
    ui.cleanup();
    await settle(20);
    LOG("e");
  });
  it("two", async () => {
    LOG("f");
    const connection = new FakeConnection(
      numbered([
        screen(),
        { type: "RUN_STARTED", threadId: "s", runId: "real" },
        { type: "RUN_STARTED", threadId: "s", runId: "refused" },
        { type: "RUN_ERROR", message: "a turn is running", code: "turn:flow.busy" },
      ]),
    );
    const ui = render(<App connection={connection} session="s" width={70} height={24} />);
    LOG("g");
    await settle(20);
    LOG("h");
    connection.close();
    ui.unmount();
    ui.cleanup();
  });
});
