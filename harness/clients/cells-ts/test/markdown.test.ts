/** `el/markdown.ts`: markup formatted, not shown — the same cases as `el/markdown.rs`. */

import { describe, expect, it } from "vitest";

import type { Line } from "../src/cells";
import { render } from "../src/el/markdown";

const runs = (l: Line): [string, string][] => l.flatMap((s) => (s.k === "t" ? [[s.text, s.cls] as [string, string]] : []));
const text = (l: Line): string => runs(l).map(([x]) => x).join("");

describe("markdown", () => {
  it("drops a heading's hashes and carries its level", () => {
    const o = render("# Title\n## Sub\n### Third\n#### Fourth", 40, false, false, null);
    expect(o.map(text)).toEqual(["Title", "━━━━━", "Sub", "───", "Third", "Fourth"]);
    expect(runs(o[0])).toEqual([["Title", "b ac"]]);
    expect(runs(o[1])[0][1]).toBe("ac");
    expect(runs(o[5])).toEqual([["Fourth", "b"]]);
  });

  it("draws no rule under a title still streaming", () => {
    expect(render("# Tit", 40, false, true, null)).toHaveLength(1);
  });

  it("formats emphasis instead of showing it", () => {
    const o = render("a **b** *c* ~~d~~ ***e*** snake_case_name _f_", 80, false, false, null);
    const r = runs(o[0]);
    expect(text(o[0])).toBe("a b c d e snake_case_name f");
    expect(r).toContainEqual(["b", "i b"]);
    expect(r).toContainEqual(["c", "i it"]);
    expect(r).toContainEqual(["d", "i st d"]);
    expect(r).toContainEqual(["e", "i b it"]);
    expect(r).toContainEqual(["f", "i it"]);
  });

  it("nests lists, hangs quotes and rules breaks", () => {
    const o = render("- a\n  - b\n    - c\n1. one\n- [ ] todo\n- [x] done\n> quoted\n---", 20, false, false, null);
    expect(o.map(text)).toEqual(["• a", "  ◦ b", "    ▪ c", "1. one", "• □ todo", "• ■ done", "│ quoted", "─".repeat(20)]);
    expect(runs(o[6])[1][1]).toBe("d2 it");
    expect(text(render("- [x] done", 20, true, false, null)[0])).toBe("• [x] done");
  });
});
