import { describe, expect, it } from "vitest";

import { frameIndex, glyphAt, pictureFrame, pixelCells, pixelFrame, spriteImage } from "../src/index";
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
      pixelCells(mark, t, "waiting", 0, 15, 8)
        .flat()
        .flatMap((c) => [c.fg, c.bg]);
    expect(flat("paper")).toContain(0x855400);
    expect(flat("graphite")).not.toContain(0x855400);
    expect(pixelCells(mark, "graphite", "idle", 0, 15, 8).flat().some((c) => c.fg !== undefined && c.bg !== undefined)).toBe(true);
  });

  it("holds the last frame of a state that does not loop, and wraps the others", () => {
    expect(pixelFrame(mark, "graphite", "done", 60_000)).toBe(mark.pixel!.themes.graphite!.done!.frames.length - 1);
    expect(pixelFrame(mark, "graphite", "static", 60_000)).toBe(0);
    const executing = pixelFrame(mark, "graphite", "executing", 60_000)!;
    expect(executing).toBeLessThan(16);
    expect(pixelFrame({ ...toy, pixel: undefined }, "graphite", "spin", 0)).toBeNull();
  });

  it("makes a picture of a frame, nearest-neighbour, square and centred", () => {
    const img = spriteImage(mark, "graphite", "static", 0, 64, 32)!;
    expect([img.w, img.h]).toEqual([64, 32]);
    const px = (x: number, y: number) => [...img.data.slice((y * 64 + x) * 4, (y * 64 + x) * 4 + 4)];
    expect(px(5, 10)).toEqual([0, 0, 0, 0]);
    const inks = new Set<string>();
    for (let i = 3; i < img.data.length; i += 4) {
      expect([0, 255]).toContain(img.data[i]);
      if (img.data[i] === 255) inks.add([...img.data.slice(i - 3, i)].join());
    }
    expect(inks.size).toBe(mark.pixelFine!.themes.graphite!.static!.palette.length);
    expect(spriteImage({ ...toy, pixel: undefined }, "graphite", "spin", 0, 20, 20)).toBeNull();
  });

  it("draws a picture from the fine frames when they have the state, else the coarse ones", () => {
    const old = { ...mark, pixelFine: undefined };
    expect(spriteImage(mark, "graphite", "thinking", 0, 128, 128)).toEqual(spriteImage(old, "graphite", "thinking", 0, 128, 128));
    expect(spriteImage(mark, "graphite", "static", 0, 128, 128)).not.toEqual(spriteImage(old, "graphite", "static", 0, 128, 128));
    expect(spriteImage(old, "graphite", "static", 0, 128, 128)).not.toBeNull();
    expect(pictureFrame(mark, "graphite", "loading", 200)).toBe(pixelFrame(mark, "graphite", "loading", 200));
  });

  it("scales by a whole number and centres what is left: a 13 px cell", () => {
    const img = spriteImage(mark, "graphite", "static", 0, 208, 208)!;
    // 6 px squares, 192 px, 8 px each side: the top-left of the ring's widest row.
    const lit = (x: number, y: number) => img.data[(y * 208 + x) * 4 + 3];
    const row = 8 + 15 * 6;
    expect(lit(8 + 1 * 6 - 1, row)).toBe(0);
    expect(lit(8 + 1 * 6, row)).toBe(255);
  });

  it("keeps the text path on the coarse frames", () => {
    expect(pixelCells(mark, "graphite", "static", 0, 16, 8)).toEqual(pixelCells({ ...mark, pixelFine: undefined }, "graphite", "static", 0, 16, 8));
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
