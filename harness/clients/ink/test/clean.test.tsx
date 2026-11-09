import { describe, expect, it } from "vitest";
import { t } from "@getorrery/cells";
import { clean, paint } from "../src/paint.js";

// As the ratatui client's `control_characters_are_drawn_not_sent`.
describe("hostile text", () => {
  it("is drawn, never sent to the terminal as an order", () => {
    expect(clean("a\x1b[2Jb\x07\tc")).toBe("a�[2Jb� c");
    const out = paint([[t("x\x1b]52;c;aGk=\x07", "i")]], "mono");
    expect(out).not.toContain("\x1b]52");
    expect(out).not.toContain("\x07");
  });
});
