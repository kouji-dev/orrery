import { describe, expect, it } from "vitest";

import { svgFor } from "../src/index";
import { mark, toy } from "./def";

describe("svgFor", () => {
  it("fills frame slots, theme statics and the size's statics", () => {
    const svg = svgFor(toy, "graphite", "spin", 1, 100);
    expect(svg).toContain('cx="50" cy="90"');
    expect(svg).toContain('stroke="#888888" stroke-width="4"');
    expect(svg).not.toContain("{{");
  });

  it("picks the size entry whose `below` exceeds the drawn size", () => {
    expect(svgFor(toy, "graphite", "spin", 0, 20)).toContain('stroke-width="12"');
    expect(svgFor(toy, "graphite", "spin", 0, 30)).toContain('stroke-width="4"');
  });

  it("takes the theme, and falls back to the first theme it has", () => {
    expect(svgFor(toy, "paper", "spin", 0)).toContain("#222222");
    expect(svgFor(toy, "violet", "spin", 0)).toContain("#888888");
  });

  it("wraps the frame and falls back to a state it has", () => {
    expect(svgFor(toy, "graphite", "spin", 3)).toBe(svgFor(toy, "graphite", "spin", 1));
    expect(svgFor(toy, "graphite", "nope", 0)).toBe(svgFor(toy, "graphite", "spin", 0));
  });

  it("fills every slot of the mark in every state", () => {
    for (const state of Object.keys(mark.states)) {
      expect(svgFor(mark, "graphite", state, 0, 150)).not.toContain("{{");
      expect(svgFor(mark, "paper", state, 0, 20)).not.toContain("{{");
    }
  });
});
