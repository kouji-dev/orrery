import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { GRAPHITE, PAPER } from "../src/palette.js";
import { roleColour, statusColour, truecolor } from "../src/theme.js";

// scripts/gen-palette.mjs is plain JS at the repo root.
const genUrl: string = new URL("../../../../scripts/gen-palette.mjs", import.meta.url).href;
const gen = (await import(/* @vite-ignore */ genUrl)) as {
  build: (css: string) => Record<"graphite" | "paper", [string, number][]>;
};
const tokens = readFileSync(
  fileURLToPath(new URL("../../../../design/system/tokens.css", import.meta.url)),
  "utf8",
);

describe("palette", () => {
  it("matches design/system/tokens.css", () => {
    const pal = gen.build(tokens);
    expect(Object.fromEntries(pal.graphite)).toEqual(GRAPHITE);
    expect(Object.fromEntries(pal.paper)).toEqual(PAPER);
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
