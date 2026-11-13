/** Fenced code's classes in every theme: the mirror of ratatui's `code_kinds_have_their_colour_in_every_theme`. */

import { describe, expect, it } from "vitest";

import { styleOf } from "../src/paint.js";

describe("fenced code colours", () => {
  it("gives keyword, string, number and comment their look in every theme", () => {
    expect(styleOf("graphite", "ck").color).toBe(styleOf("graphite", "ac").color);
    expect(styleOf("graphite", "cs").color).toBe(styleOf("graphite", "ok").color);
    expect(styleOf("graphite", "cn").color).toBe(styleOf("graphite", "at").color);
    expect(styleOf("graphite", "cc").italic).toBe(true);
    expect(styleOf("ansi-16", "cs").color).toBe("green");
    expect(styleOf("mono", "ck").color).toBeUndefined();
    expect(styleOf("mono", "ck").bold).toBe(true);
    expect(styleOf("mono", "cc").dimColor).toBe(true);
  });
});
