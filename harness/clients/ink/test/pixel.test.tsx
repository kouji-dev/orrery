/** The painter's blink and caret, and Home/End. (The mark is `mark.test.tsx`.) */

import { describe, expect, it } from "vitest";

import { t } from "@getorrery/cells";

import { homeEnd, splitKeys } from "../src/fullscreen.js";
import { defaultColours, frameKey, paint, styleOf } from "../src/paint.js";

describe("the painter", () => {
  it("blinks `blink` at 1000 ms; the caret is steady (decision 0018)", () => {
    expect(styleOf("graphite", "lv blink", 0).color).toBe("#3fb6c4");
    expect(styleOf("graphite", "lv blink", 600).color).not.toBe("#3fb6c4");
    for (const now of [0, 600, 1100, 1700]) {
      expect(styleOf("graphite", "cur", now).backgroundColor).toBe("#b0b1b3");
      expect(styleOf("mono", "cur", now).inverse).toBe(true);
    }
    expect(styleOf("ansi-16", "blink", 600).dimColor).toBe(true);
  });

  // Decision 0018: an idle screen is the same frame at every tick, so the
  // clock does not redraw (and flash) it; what moves changes the key.
  it("keys a frame by what it draws, so an idle tick redraws nothing", () => {
    const input = [[t("› ", "ac"), t("hi", "i"), t(" ", "cur")]];
    const keys = [0, 530, 1060, 1590, 2120].map((now) => frameKey(input, 40, "graphite", now));
    expect(new Set(keys).size).toBe(1);
    const running = [[t("●", "lv blink"), t(" running", "d")]];
    expect(frameKey(running, 40, "graphite", 0)).not.toBe(frameKey(running, 40, "graphite", 600));
    expect(frameKey(input, 40, "graphite", 0)).not.toBe(frameKey(input, 40, "paper", 0));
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

// Decision 0017: paper is the terminal's own background too; the rest give
// the terminal's colours back.
describe("the terminal's default colours", () => {
  it("are paper's on paper, and the terminal's own otherwise", () => {
    expect(defaultColours("paper")).toBe("\x1b]11;#f2f2f2\x07\x1b]10;#3b3b3b\x07");
    for (const k of ["graphite", "ansi-16", "mono"] as const) expect(defaultColours(k)).toBe("\x1b]111\x07\x1b]110\x07");
  });
});
