/** The pixel mark (ported from `widgets/pixel.rs`), the painter's blink and caret, and Home/End. */

import { describe, expect, it } from "vitest";

import { pixelFrames, t } from "@orrery/cells";

import { homeEnd, splitKeys } from "../src/fullscreen.js";
import { paint, styleOf } from "../src/paint.js";
import { frameAt, markRow, markTiny } from "../src/pixel.js";

describe("the pixel mark", () => {
  it("draws the banner's mark two pixels to a cell, 15 × 8", () => {
    const rows = Array.from({ length: 8 }, (_, r) => markRow("idle", 0, r, 17));
    expect(rows.every((r) => r.length === 17)).toBe(true);
    const glyphs = new Set(rows.flat().map((c) => c.ch));
    expect([...glyphs].every((g) => g === " " || g === "▀" || g === "▄")).toBe(true);
    expect(rows.flat().some((c) => c.ch === "▀" && c.fg !== undefined && c.bg !== undefined)).toBe(true);
    // The two columns past the sprite are the block's margin.
    expect(rows.every((r) => r[15]!.ch === " " && r[16]!.ch === " ")).toBe(true);
  });

  it("pools the inline mark into two braille cells in the palette's colours", () => {
    const cells = markTiny("idle", 0);
    expect(cells).toHaveLength(2);
    for (const c of cells) {
      if (c.ch === " ") continue;
      expect(c.ch.codePointAt(0)! - 0x2800).toBeGreaterThan(0);
      expect(pixelFrames.IDLE.palette).toContain(c.fg);
    }
    expect(cells.some((c) => c.ch !== " ")).toBe(true);
  });

  it("animates on the clock: frame ms·fps/1000 mod n", () => {
    const a = pixelFrames.THINKING;
    const ms = Math.ceil(1000 / a.fps);
    expect(frameAt(a, 0)).toBe(a.frames[0]);
    expect(frameAt(a, ms)).toBe(a.frames[1 % a.frames.length]);
    expect(frameAt(a, Math.ceil((a.frames.length * 1000) / a.fps))).toBe(a.frames[0]);
  });
});

describe("the painter", () => {
  it("blinks `blink` at 1000 ms and the caret at 1060 ms, half on", () => {
    expect(styleOf("graphite", "lv blink", 0).color).toBe("#3fb6c4");
    expect(styleOf("graphite", "lv blink", 600).color).not.toBe("#3fb6c4");
    expect(styleOf("graphite", "cur", 0).backgroundColor).toBe("#b0b1b3");
    expect(styleOf("graphite", "cur", 600).backgroundColor).toBeUndefined();
    expect(styleOf("mono", "cur", 0).inverse).toBe(true);
    expect(styleOf("mono", "cur", 600).inverse).toBeUndefined();
    expect(styleOf("ansi-16", "blink", 600).dimColor).toBe(true);
  });

  it("paints rows as ANSI for the normal screen: truecolor, the 16 colours, none in mono", () => {
    const row = [[t("orrery ", "b"), t("ok", "ok")]];
    expect(paint(row, "graphite")).toBe("\u001B[1;38;2;222;224;226morrery \u001B[0m\u001B[38;2;87;201;138mok\u001B[0m");
    expect(paint(row, "ansi-16")).toBe("\u001B[1morrery \u001B[0m\u001B[32mok\u001B[0m");
    expect(paint(row, "mono")).toBe("\u001B[1morrery \u001B[0mok");
  });
});

describe("Home and End", () => {
  it("are read from the raw sequences, with ctrl", () => {
    expect(homeEnd("\u001B[H")).toEqual({ code: "home", ctrl: false, shift: false });
    expect(homeEnd("\u001B[4~")).toEqual({ code: "end", ctrl: false, shift: false });
    expect(homeEnd("\u001BOF")).toEqual({ code: "end", ctrl: false, shift: false });
    expect(homeEnd("\u001B[1;5F")).toEqual({ code: "end", ctrl: true, shift: false });
    expect(homeEnd("\u001B[1;5H")).toEqual({ code: "home", ctrl: true, shift: false });
    expect(homeEnd("x")).toBeNull();
  });

  it("splits a read of several keys: ^C^C is two ctrl+c, text keeps its Enter", () => {
    expect(splitKeys("\u0003\u0003")).toEqual([
      { code: "char", ch: "c", ctrl: true },
      { code: "char", ch: "c", ctrl: true },
    ]);
    expect(splitKeys("hi\r\u001B")).toEqual([{ code: "char", ch: "hi\r" }, { code: "esc" }]);
  });
});
