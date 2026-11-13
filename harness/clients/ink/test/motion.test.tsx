/**
 * Audit item 105: reduced motion (`[ui] motion = "reduced"`, `ORRERY_REDUCED_MOTION`)
 * and the screen-reader mode (`[ui] screenReader`, `ORRERY_SCREEN_READER`), as the
 * ratatui client has them.
 */

import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { render } from "ink-testing-library";
import { afterEach, describe, expect, it } from "vitest";

import { type Line, spin, t } from "@getorrery/cells";
import type { Frame } from "@getorrery/client";
import type { AnimDef } from "@getorrery/protocol";

import { App, type Said, sayState } from "../src/app.js";
import { FakeConnection, settle } from "./fake.js";
import { tickMs } from "../src/fullscreen.js";
import { type Anims, markCells, setReduced, shownAt } from "../src/mark.js";
import { accessFrom, detectTheme, frameKey } from "../src/paint.js";

const here = dirname(fileURLToPath(import.meta.url));
const mark: AnimDef = JSON.parse(
  readFileSync(join(here, "../../../core/crates/orrery-client-host/assets/orrery.anim.json"), "utf8"),
);
const anims: Anims = { orrery: mark };

afterEach(() => setReduced(false));

describe("reduced motion", () => {
  it("ticks once a second while a turn runs: ten redraws at most in ten seconds", () => {
    expect(10_000 / tickMs(true, true)).toBeLessThanOrEqual(10);
    expect(tickMs(true, false)).toBe(140);
    expect(tickMs(false, false)).toBe(530);
  });

  it("draws the settled frame: a loop's first, a one-shot's last, whatever the clock", () => {
    setReduced(true);
    const at = (now: number) => markCells(anims, "graphite", "orrery", "thinking", now, 3, 16, 8);
    expect(at(700)).toEqual(at(0));
    expect(at(5_000)).toEqual(at(0));
    expect(shownAt(mark, "thinking", 700, true)).toBe(0);
    expect(shownAt(mark, "done", 0, true)).toBe(3_600_000);
    expect(shownAt(mark, "thinking", 700, false)).toBe(700);
  });

  it("holds spinners, marks and blinking still, so the frame does not move", () => {
    const rows: Line[] = [
      [spin("lv"), t(" working", "d")],
      [t(" ".repeat(16), "pixel:orrery:thinking:0:8")],
      [t("●", "ac blink")],
    ];
    setReduced(true);
    expect(frameKey(rows, 40, "graphite", 70, anims)).toBe(frameKey(rows, 40, "graphite", 9_800, anims));
    setReduced(false);
    expect(frameKey(rows, 40, "graphite", 70, anims)).not.toBe(frameKey(rows, 40, "graphite", 9_800, anims));
  });
});

describe("the screen reader", () => {
  it("implies reduced motion and the mono theme; unset is full motion", () => {
    expect(accessFrom({})).toEqual({ reducedMotion: false, screenReader: false });
    expect(accessFrom({ ORRERY_REDUCED_MOTION: "1" })).toEqual({ reducedMotion: true, screenReader: false });
    expect(accessFrom({ ORRERY_SCREEN_READER: "true", ORRERY_REDUCED_MOTION: "0" })).toEqual({
      reducedMotion: true,
      screenReader: true,
    });
    expect(detectTheme({ ORRERY_SCREEN_READER: "1", ORRERY_THEME: "graphite" })).toBe("mono");
  });

  it("draws inline under a declared fullscreen layout and says the state as a line", async () => {
    const ui = {
      root: "root",
      nodes: {
        root: { type: "layout", mode: "fullscreen", children: ["banner", "thread", "input", "footer"] },
        banner: { type: "banner", name: "Orrery", version: "0.1.0", workspace: "~/w", trusted: true, model: "local · m" },
        thread: { type: "thread" },
        input: { type: "input", placeholder: "Say something", mode: "prompt", commands: [] },
        footer: { type: "footer", children: ["status"] },
        status: { type: "status", state: "thinking", title: "thinking" },
      },
    };
    const frames = [
      { type: "STATE_SNAPSHOT", snapshot: { ui } },
      { type: "RUN_STARTED", threadId: "s", runId: "r1" },
    ].map((f, i) => ({ ...f, seq: i + 1 }) as unknown as Frame);
    const connection = new FakeConnection(frames);
    const out = render(<App connection={connection} session="s" width={60} height={24} screenReader />);
    await settle(10);
    // The testing library renders in debug mode: each frame is all static output so far, then the live region.
    const all = out.lastFrame() ?? "";
    expect(all.split("\n").filter((l) => l.trim() === "thinking")).toHaveLength(1);
    // The fullscreen banner's facts never draw: this is the inline screen.
    expect(all).not.toContain("~/w");
    connection.close();
    await settle(4);
    out.unmount();
  });

  it("hears a turn in order: its prompt, thinking, the answer, then done", async () => {
    const ui = {
      root: "root",
      nodes: {
        root: { type: "layout", mode: "fullscreen", children: ["thread", "input", "footer"] },
        thread: { type: "thread" },
        input: { type: "input", placeholder: "Say something", mode: "prompt", commands: [] },
        footer: { type: "footer", children: ["status"] },
        status: { type: "status", state: "idle", title: "ready" },
      },
      turns: { r1: { echo: "hello there" } },
    };
    const state = (s: string) => ({ type: "STATE_DELTA", delta: [{ op: "replace", path: "/ui/nodes/status/state", value: s }] });
    const frames = [
      { type: "STATE_SNAPSHOT", snapshot: { ui } },
      { type: "RUN_STARTED", threadId: "s", runId: "r1" },
      state("thinking"),
      { type: "TEXT_MESSAGE_START", messageId: "m", role: "assistant" },
      { type: "TEXT_MESSAGE_CONTENT", messageId: "m", delta: "three crates" },
      { type: "TEXT_MESSAGE_END", messageId: "m" },
      { type: "RUN_FINISHED", threadId: "s", runId: "r1" },
      state("done"),
    ].map((f, i) => ({ ...f, seq: i + 1 }) as unknown as Frame);
    const connection = new FakeConnection(frames);
    const out = render(<App connection={connection} session="s" width={60} height={24} screenReader />);
    await settle(20);
    // Debug mode: the last frame is the whole scrollback, in order, then the live region.
    const lines = (out.lastFrame() ?? "").split("\n").map((l) => l.trim());
    const once = (hit: (l: string) => boolean): number => {
      expect(lines.filter(hit), lines.join("\n")).toHaveLength(1);
      return lines.findIndex(hit);
    };
    const prompt = once((l) => l === "> hello there");
    const thinking = once((l) => l === "thinking");
    const answer = once((l) => l.includes("three crates"));
    const done = once((l) => l.startsWith("done ·"));
    expect([prompt < thinking, thinking < answer, answer < done]).toEqual([true, true, true]);
    connection.close();
    await settle(4);
    out.unmount();
  });

  it("is told each state change once, as one line", () => {
    const said: Said = { key: null, running: false, since: 0 };
    expect(sayState({ state: "thinking", title: "thinking · 1s" }, said, 1_000)).toBe("thinking");
    expect(sayState({ state: "thinking", title: "thinking · 2s" }, said, 2_000)).toBeNull();
    expect(sayState({ state: "done", title: "done" }, said, 5_000)).toBe("done · 4s");
    expect(sayState({ state: "done", title: "done" }, said, 6_000)).toBeNull();
    expect(sayState({ state: "idle", title: "ready" }, said, 7_000)).toBeNull();
    expect(sayState({ state: "thinking", title: "" }, said, 8_000)).toBe("thinking");
  });
});
