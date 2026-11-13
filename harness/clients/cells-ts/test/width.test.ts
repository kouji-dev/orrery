/** Display width in `cells.ts`: the same cases as `wide_characters_wrap_at_the_right_column` in `lib.rs`. */

import { describe, expect, it } from "vitest";

import { type Line, chars, flow, hfit, t, tr, trL, wrap } from "../src/cells";
import { render } from "../src/el/markdown";

const plain = (l: Line): string => l.map((s) => (s.k === "t" ? s.text : "")).join("");

describe("wide characters", () => {
  it("count two cells, a combining mark none", () => {
    expect(chars("日本語")).toBe(6);
    expect(chars("ok 🚀")).toBe(5);
    expect(chars("e\u0301")).toBe(1);
    expect(chars("abc")).toBe(3);
  });

  it("wrap at the right column", () => {
    expect(flow([t("日本語日本語", "i")], 7).map(plain)).toEqual(["日本語", "日本語"]);
    expect(flow([t("🚀🚀🚀🚀", "i")], 5).map(plain)).toEqual(["🚀🚀", "🚀🚀"]);
    expect(wrap("日本語日本語", 7)).toEqual(["日本語", "日本語"]);
    expect(wrap("a 🚀🚀🚀", 5)).toEqual(["a", "🚀🚀", "🚀"]);
    expect(hfit([t("日本語", "i")], 5)).toEqual([t("日本", "i"), t("…", "i")]);
    expect(tr("日本語", 4)).toBe("日…");
    expect(trL("日本語", 4)).toBe("…語");
  });

  it("chunk a long word in one pass", () => {
    expect(wrap("abcdefghij", 4)).toEqual(["abcd", "efgh", "ij"]);
    expect(wrap("x".repeat(100_000), 80).length).toBe(1250);
  });

  it("parse one long line in linear time", () => {
    const at = Date.now();
    const rows = render("word **b** ".repeat(20_000), 80, false, true, null);
    expect(rows.length).toBe(1);
    expect(Date.now() - at).toBeLessThan(5000);
  });
});
