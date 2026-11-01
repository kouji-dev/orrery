/**
 * The mouse, fullscreen: the scrollbar takes a click (jump there) and a drag
 * (follow the pointer), and a block's header — an attached agent's result —
 * opens and folds with a click, as Ctrl+O does for the newest one.
 */

import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { describe, expect, it } from "vitest";

import { type Frame, SurfaceStore } from "@getorrery/client";

import { parseMouse } from "../src/fullscreen.js";
import { Screen } from "../src/screen.js";

const here = dirname(fileURLToPath(import.meta.url));

function numbered(list: object[]): Frame[] {
  return list.map((f, i) => ({ ...f, seq: i + 1 }) as unknown as Frame);
}

function screenDoc(): object {
  const nodes = {
    root: { type: "layout", mode: "fullscreen", children: ["banner", "thread", "input", "footer"] },
    banner: { type: "banner", name: "Orrery", version: "0.1.0", workspace: "~/w", trusted: true, model: "local · m" },
    thread: { type: "thread" },
    input: { type: "input", placeholder: "Say something", mode: "prompt", commands: [] },
    footer: { type: "footer", children: ["status"] },
    status: { type: "status", state: "idle", title: "ready" },
  };
  return { type: "STATE_SNAPSHOT", snapshot: { ui: { root: "root", nodes } } };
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

function screenOf(frames: object[]): Screen {
  const store = new SurfaceStore();
  for (const f of numbered(frames)) store.apply(f);
  const s = new Screen(store, "graphite");
  s.sync();
  return s;
}

const text = (s: Screen): string => Screen.text(s.draw(60, 20));

describe("the mouse", () => {
  it("reads SGR reports: a press, a drag, a release, the wheel", () => {
    expect(parseMouse("\u001B[<0;60;3M\u001B[<32;60;9M\u001B[<0;60;9m\u001B[<64;5;5M\u001B[<65;5;5M")).toEqual([
      { t: "press", col: 59, row: 2 },
      { t: "drag", col: 59, row: 8 },
      { t: "release" },
      { t: "wheel", rows: 3 },
      { t: "wheel", rows: -3 },
    ]);
    expect(parseMouse("plain text")).toEqual([]);
  });

  it("jumps the thread where the scrollbar is clicked, and follows a drag", () => {
    const s = screenOf([screenDoc(), ...turns(40)]);
    text(s);
    const bar = s.bar!;
    expect(bar.scrollable).toBe(true);
    expect(s.scroll).toBe(0);

    expect(s.click(bar.x, bar.y)).toBe(true);
    text(s);
    const top = s.scroll;
    expect(top).toBeGreaterThan(0);
    expect(text(s)).toContain("answer 0");

    s.drag(bar.x, bar.y + Math.floor(bar.th / 2));
    text(s);
    expect(s.scroll).toBeGreaterThan(0);
    expect(s.scroll).toBeLessThan(top);

    s.drag(bar.x, bar.y + bar.th + 5);
    text(s);
    expect(s.scroll).toBe(0);

    s.release();
    s.drag(bar.x, bar.y);
    text(s);
    expect(s.scroll).toBe(0);
    expect(s.click(bar.x - 10, bar.y)).toBe(false);
  });

  it("opens and folds an agent's result with ctrl+o and with a click on its header", () => {
    const fixture = readFileSync(join(here, "../../conformance/ui-agent-result.jsonl"), "utf8");
    const events = fixture
      .split("\n")
      .filter((l) => l.startsWith('{"ev"'))
      .map((l) => (JSON.parse(l) as { ev: object }).ev);
    const s = screenOf([screenDoc(), ...events]);
    expect(text(s)).toContain("+2 lines · ctrl+o");

    s.key({ code: "char", ch: "o", ctrl: true });
    const open = text(s);
    expect(open).toContain("▾ code-reviewer");
    expect(open).toContain("the error is swallowed");

    s.key({ code: "char", ch: "o", ctrl: true });
    const folded = text(s);
    expect(folded).not.toContain("the error is swallowed");

    const row = folded.split("\n").findIndex((l) => l.includes("▸ code-reviewer"));
    expect(row).toBeGreaterThanOrEqual(0);
    expect(s.click(3, row)).toBe(true);
    expect(text(s)).toContain("the error is swallowed");
  });
});
