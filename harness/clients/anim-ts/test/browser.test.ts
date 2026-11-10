/**
 * `@getorrery/anim/browser` (platform plan 05): the SVG frames drawn directly,
 * with the terminal entry's frame timing, and nothing from `node:`.
 */

import { readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { describe, expect, it } from "vitest";

import { AnimPlayer, type AnimFrame, type Scheduler, chooseBrowser, frameAt, msToNext, playing, svgAt, svgDataUrl } from "../src/browser";
import { frameIndex, svgFor } from "../src/index";
import { mark, toy } from "./def";

const src = join(dirname(fileURLToPath(import.meta.url)), "../src");

function reachable(entry: string): { files: Set<string>; bare: Set<string> } {
  const files = new Set<string>();
  const bare = new Set<string>();
  const walk = (file: string) => {
    if (files.has(file)) return;
    files.add(file);
    const text = readFileSync(file, "utf8");
    for (const m of text.matchAll(/^\s*(import|export)\s+(type\s+)?[^;]*?from\s+"([^"]+)"/gms)) {
      if (m[2]) continue;
      const s = m[3]!;
      if (s.startsWith(".")) walk(resolve(dirname(file), s.replace(/\.js$/, ".ts")));
      else bare.add(s);
    }
  };
  walk(join(src, entry));
  return { files, bare };
}

/** A clock the test moves. */
function fakeClock(): Scheduler & { advance(ms: number): void; pending(): number } {
  let now = 0;
  let timers: Array<{ at: number; run: () => void; id: number }> = [];
  let next = 0;
  return {
    now: () => now,
    after(ms, run) {
      const id = (next += 1);
      timers.push({ at: now + ms, run, id });
      return () => (timers = timers.filter((t) => t.id !== id));
    },
    advance(ms) {
      const end = now + ms;
      for (;;) {
        timers.sort((a, b) => a.at - b.at);
        const t = timers[0];
        if (!t || t.at > end) break;
        timers.shift();
        now = t.at;
        t.run();
      }
      now = end;
    },
    pending: () => timers.length,
  };
}

describe("the browser entry", () => {
  it("reaches no node: module, no resvg, no zlib", () => {
    const { files, bare } = reachable("browser.ts");
    const names = [...files].map((f) => f.replaceAll("\\", "/").split("/src/")[1]);
    expect(names).not.toContain("raster.ts");
    expect(names).not.toContain("encode.ts");
    expect(names).not.toContain("detect.ts");
    expect([...bare].filter((s) => s.startsWith("node:") || s.includes("resvg"))).toEqual([]);
  });

  it("is exported as `./browser`", () => {
    const pkg = JSON.parse(readFileSync(join(src, "../package.json"), "utf8")) as { exports: Record<string, string> };
    expect(pkg.exports["./browser"]).toBe("./src/browser.ts");
    expect(pkg.exports["."]).toBe("./src/index.ts");
  });

  it("chooses svg, or glyphs in mono", () => {
    expect(chooseBrowser(false)).toEqual({ mode: "svg" });
    expect(chooseBrowser(true)).toEqual({ mode: "glyphs" });
  });
});

describe("frame timing", () => {
  it("matches the terminal's frameIndex for every state of the mark", () => {
    for (const [state, spec] of Object.entries(mark.states)) {
      for (const ms of [0, 40, 83, 500, 1999, 4321, 10_000]) {
        expect(frameAt(mark, state, ms)).toBe(frameIndex(spec, ms));
      }
    }
  });

  it("loops, loops back to loopFrom, and holds a one-shot's last frame", () => {
    // idle loops: one loop is its frames at its fps.
    const loop = (mark.states.idle!.frames / mark.states.idle!.fps) * 1000;
    expect(frameAt(mark, "idle", loop)).toBe(0);
    expect(frameAt(mark, "idle", loop + 1000 / mark.states.idle!.fps)).toBe(1);
    // done plays once and holds its last frame.
    expect(frameAt(mark, "done", 60_000)).toBe(mark.states.done!.frames - 1);
    // static: one still frame.
    expect(frameAt(mark, "static", 60_000)).toBe(0);
    // An unknown state plays idle.
    expect(playing(mark, "nope")).toEqual(playing(mark, "idle"));
  });

  it("says when the next frame is due, and never for a held one-shot", () => {
    const idle = playing(mark, "idle");
    expect(msToNext(idle, 0)).toBe(125);
    expect(msToNext(idle, 100)).toBe(25);
    expect(msToNext(playing(mark, "done"), 60_000)).toBeNull();
  });

  it("draws the SVG frame directly, every slot filled, per theme and size", () => {
    const svg = svgAt(toy, "graphite", "spin", 500, 100);
    expect(svg).toBe(svgFor(toy, "graphite", "spin", 1, 100));
    for (const state of Object.keys(mark.states)) {
      expect(svgAt(mark, "paper", state, 250, 20)).not.toContain("{{");
      expect(svgAt(mark, "graphite", state, 250, 150)).toMatch(/^<svg/);
    }
    expect(svgDataUrl("<svg/>")).toBe("data:image/svg+xml;charset=utf-8,%3Csvg%2F%3E");
  });
});

describe("AnimPlayer", () => {
  it("calls back with the first frame, then once per frame at the state's fps", () => {
    const clock = fakeClock();
    const frames: AnimFrame[] = [];
    const p = new AnimPlayer(toy, "spin", (f) => frames.push(f), { scheduler: clock, px: 100 });
    expect(frames.map((f) => f.index)).toEqual([0]);
    clock.advance(499);
    expect(frames).toHaveLength(1);
    clock.advance(1);
    expect(frames.map((f) => f.index)).toEqual([0, 1]);
    clock.advance(500);
    expect(frames.map((f) => f.index)).toEqual([0, 1, 0]);
    expect(frames[1]!.svg).toContain('cx="50" cy="90"');
    p.destroy();
    clock.advance(5000);
    expect(frames).toHaveLength(3);
    expect(clock.pending()).toBe(0);
  });

  it("stops scheduling a one-shot at its last frame, and restarts on a new state", () => {
    const clock = fakeClock();
    const frames: AnimFrame[] = [];
    const p = new AnimPlayer(mark, "done", (f) => frames.push(f), { scheduler: clock });
    clock.advance(10_000);
    const last = mark.states["done"]!.frames - 1;
    expect(frames.at(-1)!.index).toBe(last);
    expect(frames).toHaveLength(last + 1);
    expect(clock.pending()).toBe(0);
    p.setState("thinking");
    expect(frames.at(-1)).toMatchObject({ state: "thinking", index: 0 });
    expect(clock.pending()).toBe(1);
    p.destroy();
  });

  it("holds the last frame when still, and draws glyphs in mono", () => {
    const clock = fakeClock();
    const frames: AnimFrame[] = [];
    const p = new AnimPlayer(toy, "spin", (f) => frames.push(f), { scheduler: clock, still: true });
    clock.advance(5000);
    expect(frames).toHaveLength(1);
    expect(frames[0]!.index).toBe(toy.states["spin"]!.frames - 1);
    expect(clock.pending()).toBe(0);
    p.setMode({ mode: "glyphs" });
    // Still: the first glyph.
    expect(frames.at(-1)!.glyph).toBe("-");
    p.setStill(false);
    // Moving again, on the clock (5 s in): a glyph every 100 ms.
    clock.advance(250);
    expect(frames.slice(2).map((f) => f.glyph)).toEqual(["|", "/", "-"]);
    expect(frames.at(-1)!.svg).toBeNull();
    p.destroy();
  });
});
