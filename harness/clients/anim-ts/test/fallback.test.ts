import { describe, expect, it } from "vitest";

import { frameIndex, glyphAt, pixelCells } from "../src/index";
import { mark, toy } from "./def";

describe("frameIndex", () => {
  const loop = { fps: 10, frames: 4, loop: true };
  it("wraps a loop and holds a one-shot", () => {
    expect(frameIndex(loop, 0)).toBe(0);
    expect(frameIndex(loop, 100)).toBe(1);
    expect(frameIndex(loop, 450)).toBe(0);
    expect(frameIndex({ ...loop, loop: false }, 10_000)).toBe(3);
    expect(frameIndex({ fps: 0, frames: 4, loop: true }, 500)).toBe(0);
  });
  it("replays from loopFrom after the intro", () => {
    const s = { fps: 10, frames: 6, loop: true, loopFrom: 4 };
    expect([0, 500, 600, 700, 800].map((ms) => frameIndex(s, ms))).toEqual([0, 5, 4, 5, 4]);
  });
});

describe("the pixel path, from the definition", () => {
  it("draws a box two pixels to a cell, with half blocks", () => {
    const rows = pixelCells(toy, "graphite", "spin", 0, 4, 2);
    expect(rows).toHaveLength(2);
    expect(rows[0]).toHaveLength(4);
    // Frame 0: 'a..b' over a clear row: top pixel only.
    expect(rows[0]![0]).toEqual({ ch: "▀", fg: 0xff0000 });
    expect(rows[0]![1]).toEqual({ ch: " " });
    // Rows 2-3 are '....' over 'b..a': bottom pixel only.
    expect(rows[1]![0]).toEqual({ ch: "▄", fg: 0x00ff00 });
    expect(rows[1]![3]).toEqual({ ch: "▄", fg: 0xff0000 });
  });

  it("advances on the clock and pads past the sprite with blanks", () => {
    const a = pixelCells(toy, "graphite", "spin", 0, 6, 2);
    expect(a[0]!.slice(4)).toEqual([{ ch: " " }, { ch: " " }]);
    const b = pixelCells(toy, "graphite", "spin", 500, 4, 2);
    // Frame 1: '....' over '.ab.' -> bottom pixel only, then green over red.
    expect(b[0]![1]).toEqual({ ch: "▄", fg: 0xff0000 });
    expect(b[1]![1]).toEqual({ ch: "▀", fg: 0x00ff00 });
  });

  it("pools a one-row box into braille dots", () => {
    const cells = pixelCells(mark, "graphite", "idle", 0, 2, 1)[0]!;
    expect(cells).toHaveLength(2);
    expect(cells.some((c) => c.ch !== " ")).toBe(true);
    for (const c of cells) if (c.ch !== " ") expect(c.ch.codePointAt(0)! - 0x2800).toBeGreaterThan(0);
  });

  it("uses the paper frames on paper", () => {
    const flat = (t: string) =>
      pixelCells(mark, t, "idle", 0, 15, 8)
        .flat()
        .flatMap((c) => [c.fg, c.bg]);
    expect(flat("paper")).toContain(0xd42f7c);
    expect(flat("graphite")).not.toContain(0xd42f7c);
    expect(pixelCells(mark, "graphite", "idle", 0, 15, 8).flat().some((c) => c.fg !== undefined && c.bg !== undefined)).toBe(true);
  });

  it("is blank when the definition has no pixel sprite", () => {
    const bare = { ...toy, pixel: undefined };
    expect(pixelCells(bare, "graphite", "spin", 0, 3, 1)[0]).toEqual([{ ch: " " }, { ch: " " }, { ch: " " }]);
  });
});

describe("the glyph path", () => {
  it("steps through the state's glyphs by ms", () => {
    expect(glyphAt(toy, "spin", 0)).toBe("-");
    expect(glyphAt(toy, "spin", 250)).toBe("|");
    expect(glyphAt(toy, "spin", 400)).toBe("-");
  });
  it("has the mark's glyphs for every state, and a fallback state for an unknown one", () => {
    for (const s of Object.keys(mark.states)) expect(glyphAt(mark, s, 0)).not.toBe("");
    expect(glyphAt(toy, "nope", 0)).toBe("-");
    expect(glyphAt({ ...toy, glyphs: {} }, "spin", 0)).toBe("");
  });
});
