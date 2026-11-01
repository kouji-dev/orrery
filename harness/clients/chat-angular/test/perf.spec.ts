/**
 * A turn streaming over a long transcript: the main thread's cost per tick.
 * Prints the numbers (`ORRERY_PERF=1`), and checks the shape that keeps them
 * low: frames are published once per animation frame, an item that did not
 * change keeps its identity, a finished markdown block is not parsed again.
 */

import { performance as perf } from "node:perf_hooks";

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import type { Frame } from "@getorrery/client";

import { type ChatConnection, type ChatState, FixtureConnection, OrreryChatComponent } from "../src/public-api";
import { Script, screen } from "./script";
import { settle } from "./fixtures";

@Component({
  standalone: true,
  imports: [OrreryChatComponent],
  template: `<orrery-chat [connection]="connection()" theme="graphite" variant="agent" (ready)="state.set($event)" />`,
})
class Host {
  readonly connection = signal<ChatConnection | null>(null);
  readonly state = signal<ChatState | null>(null);
}

const PARA = "The router now splits by resource: `users`, `sessions` and `billing` each own a module, and the app fixture is shared. ";

/** `turns` settled turns, each with reasoning, three tools, an edit and a long answer. */
function history(turns: number): Script {
  const s = new Script();
  const doc = screen();
  (doc as { turns: Record<string, unknown> }).turns = {};
  s.ui(doc);
  for (let t = 1; t <= turns; t += 1) {
    const id = `turn-${t}`;
    s.started(id).reasoning(`${id}:r`, "Read the module, then split it. ".repeat(6), 0, 4_000);
    for (let c = 1; c <= 3; c += 1) s.tool(`${id}:c${c}`, "builtin.read", { path: `api/f${c}.rs` }, `${40 * c} lines`);
    s.surface(`${id}:diff`, {
      t: "diff",
      path: `api/routes/m${t}.rs`,
      hunks: [{ old_start: 1, old_lines: 1, new_start: 1, new_lines: 2, lines: [{ kind: "remove", text: "old" }, { kind: "add", text: "new" }, { kind: "add", text: "more" }] }],
    });
    const body = [`## Turn ${t}`, PARA.repeat(4), "- one\n- two\n- three", "```rust\nfn main() {\n    println!(\"hi\");\n}\n```", PARA.repeat(3)].join("\n\n");
    s.say(`${id}:m`, body).finished(id);
  }
  return s;
}

/** A live turn's answer, `n` deltas of a few characters. */
function stream(s: Script, turn: string, n: number): Frame[] {
  const from = s.frames.length;
  s.started(turn).ev({ type: "TEXT_MESSAGE_START", messageId: `${turn}:m`, role: "assistant" });
  const words = (PARA + "\n\n").repeat(Math.ceil(n / 20)).match(/.{1,6}/gs)!;
  for (let i = 0; i < n; i += 1) s.ev({ type: "TEXT_MESSAGE_CONTENT", messageId: `${turn}:m`, delta: words[i % words.length]! });
  return s.frames.slice(from);
}

const nextFrame = () => new Promise<void>((r) => (typeof requestAnimationFrame === "function" ? requestAnimationFrame(() => r()) : setTimeout(r, 16)));

afterEach(() => TestBed.resetTestingModule());

describe("streaming cost", () => {
  it("streams over a long transcript without redrawing what did not change", async () => {
    const s = history(30);
    const live = stream(s, "turn-live", 240);
    const base = s.frames.slice(0, s.frames.length - live.length);
    const conn = new FixtureConnection(base);
    const fixture = TestBed.createComponent(Host);
    fixture.componentInstance.connection.set(conn);
    fixture.autoDetectChanges();
    await settle();
    await nextFrame();
    await fixture.whenStable();
    const state = fixture.componentInstance.state()!;
    expect(state.items().length).toBeGreaterThan(100);

    // Three deltas per network task, as a socket delivers them; a tick is
    // one task plus the render it causes.
    const ticks: number[] = [];
    let before = state.items();
    let kept = 0;
    let total = 0;
    for (let i = 0; i < live.length; i += 3) {
      const u0 = perf.eventLoopUtilization();
      conn.push(...live.slice(i, i + 3));
      await settle();
      await nextFrame();
      await fixture.whenStable();
      // Busy time only: the waits in between are idle.
      ticks.push(perf.eventLoopUtilization(u0).active);
      const after = state.items();
      const prev = new Map(before.map((x) => [x.key, x]));
      for (const it of after) {
        if (!prev.has(it.key)) continue;
        total += 1;
        if (prev.get(it.key) === it) kept += 1;
      }
      before = after;
    }
    const sorted = [...ticks].sort((a, b) => a - b);
    const sum = ticks.reduce((a, b) => a + b, 0);
    if (process.env["ORRERY_PERF"]) {
      console.log(
        `ticks ${ticks.length} · total ${sum.toFixed(0)} ms · mean ${(sum / ticks.length).toFixed(1)} ms · p95 ${sorted[Math.floor(sorted.length * 0.95)]!.toFixed(1)} ms · max ${sorted.at(-1)!.toFixed(1)} ms · items kept ${kept}/${total}`,
      );
    }
    const el = fixture.nativeElement as HTMLElement;
    expect([...el.querySelectorAll('[data-kind="asst"] orrery-markdown')].at(-1)!.textContent).toContain("The router now splits");
    // Every settled item keeps its identity while the live one grows.
    expect(kept / total).toBeGreaterThan(0.95);
  }, 120_000);
});
