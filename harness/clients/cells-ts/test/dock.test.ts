/** The dock's choices: a long list scrolls around the cursor, a model id is never cut — as `ratatui/tests/long_question.rs`. */

import { describe, expect, it } from "vitest";

import { type Item, plain } from "../src/cells";
import { DOCK_ROWS, dock } from "../src/el/chrome";

const lines = (selected: number, n: number, w = 80): string[] =>
  dock(
    {
      title: "Set up Anthropic",
      prompt: "Which model to use?",
      items: Array.from({ length: n }, (_, i) => ({
        label: `claude-sonnet-4-5-202509${String(i + 1).padStart(2, "0")}`,
        detail: "",
      })),
      selected,
    },
    w,
    false,
  ).flatMap((i: Item) => (i.k === "line" ? [plain(i.line)] : []));

describe("dock", () => {
  it("shows a window of a long list, the rest counted", () => {
    const top = lines(0, 40);
    expect(top.some((l) => l.includes("claude-sonnet-4-5-20250901"))).toBe(true);
    expect(top.some((l) => l.includes("30 more below"))).toBe(true);
    expect(top.filter((l) => l.includes("claude-sonnet")).length).toBe(DOCK_ROWS);
    const end = lines(39, 40);
    expect(end.some((l) => l.includes("❯ claude-sonnet-4-5-20250940"))).toBe(true);
    expect(end.some((l) => l.includes("30 more above"))).toBe(true);
  });

  it("a short list shows every choice, nothing counted", () => {
    const all = lines(0, 3);
    expect(all.filter((l) => l.includes("claude-sonnet")).length).toBe(3);
    expect(all.some((l) => l.includes("more"))).toBe(false);
  });
});
