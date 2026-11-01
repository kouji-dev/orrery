import { describe, expect, it } from "vitest";
import { GRAPHITE, PAPER } from "../src/palette.js";
import { roleColour, statusColour, truecolor } from "../src/theme.js";

import { tokens } from "@getorrery/styles/tokens";

describe("palette", () => {
  it("reads ui/styles tokens", () => {
    const n = (v: string) => parseInt(v.slice(1), 16);
    expect(GRAPHITE.bg).toBe(n(tokens.graphite["term-bg"]));
    expect(GRAPHITE.accent).toBe(n(tokens.graphite.accent));
    expect(PAPER.bg).toBe(n(tokens.paper["term-bg"]));
    expect(PAPER.termBody).toBe(n(tokens.paper["term-body"]));
    expect(GRAPHITE.addBg).toBe(0);
    expect(PAPER.addBg).not.toBe(0);
  });

  it("carries the Graphite anchors", () => {
    expect(GRAPHITE.accent).toBe(0xa855f7);
    expect(GRAPHITE.ok).toBe(0x57c98a);
    expect(GRAPHITE.er).toBe(0xe06c7a);
  });
});

describe("theme colours", () => {
  it("uses token hex in truecolor and named colours below", () => {
    expect(roleColour("live", true)).toBe("#3fb6c4");
    expect(roleColour("live", false)).toBe("cyan");
    expect(roleColour("del", false)).toBe("red");
  });

  it("detects truecolor and degrades", () => {
    expect(truecolor({ COLORTERM: "truecolor" })).toBe(true);
    expect(truecolor({ COLORTERM: "truecolor", NO_COLOR: "1" })).toBe(false);
    expect(truecolor({ ORRERY_THEME: "ansi-16", COLORTERM: "24bit" })).toBe(false);
    expect(truecolor({ TERM: "dumb" })).toBe(false);
  });

  it("statuses stay coloured", () => {
    expect(statusColour("done")).toBeTruthy();
  });
});
