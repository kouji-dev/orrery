import { describe, expect, it } from "vitest";
import { fitted, remember, VIEW_MAX, type ViewState } from "../views/viewstate";

const at = (line: number, column: number) => ({ anchor: { line, column }, head: { line, column } });

describe("view state per file", () => {
  it("keeps the newest, and drops the oldest past the cap", () => {
    const m = new Map<string, ViewState>();
    for (let i = 0; i < VIEW_MAX + 5; i++) remember(m, `/f${i}`, { scroll: { x: 0, y: i } });
    expect(m.size).toBe(VIEW_MAX);
    expect(m.has("/f0")).toBe(false);
    expect(m.has("/f5")).toBe(true);
    // Stored again: the newest, so the next drop takes another.
    remember(m, "/f5", { scroll: { x: 0, y: 1 } }, VIEW_MAX);
    remember(m, "/new", {}, VIEW_MAX);
    expect([m.has("/f5"), m.has("/f6"), m.get("/f5")?.scroll?.y]).toEqual([true, false, 1]);
  });

  it("keeps a line that still exists, else clamps to the text as reloaded", () => {
    expect(fitted([at(2, 3)], "a\nbb\nccccc")).toEqual([at(2, 3)]);
    expect(fitted([at(9, 4)], "a\nbb")).toEqual([at(1, 2)]);
    expect(fitted([{ anchor: { line: 0, column: 0 }, head: { line: 5, column: 1 } }], "")).toEqual([at(0, 0)]);
  });
});
