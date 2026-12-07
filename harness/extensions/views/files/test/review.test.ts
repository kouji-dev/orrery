import { describe, expect, it } from "vitest";
import { whereOf } from "../views/markdown";
import { lineAtY, markRange, QUOTE_MAX, quoteOf, selectedLines, span, spanOf, withQuote } from "../views/review";

describe("a drag over the line numbers", () => {
  it("names the same lines dragged down or up", () => {
    expect(span(7, 9)).toEqual({ start: 7, end: 9 });
    expect(span(9, 7)).toEqual({ start: 7, end: 9 });
    expect(span(4, 4)).toEqual({ start: 4, end: 4 });
  });

  it("finds the line under the pointer from the Editor's boxes, a wrapped line taller", () => {
    const boxes = [
      { line: 3, top: 100, height: 20 },
      { line: 4, top: 120, height: 40 },
      { line: 5, top: 160, height: 20 },
    ];
    expect(lineAtY(boxes, 100)).toBe(3);
    expect(lineAtY(boxes, 119.9)).toBe(3);
    expect(lineAtY(boxes, 150)).toBe(4);
    expect(lineAtY(boxes, 179)).toBe(5);
    expect(lineAtY(boxes, 99)).toBeUndefined();
    expect(lineAtY(boxes, 180)).toBeUndefined();
    expect(lineAtY([], 10)).toBeUndefined();
  });

  it("takes an Editor selection's lines either way round", () => {
    expect(selectedLines({ anchor: { line: 11 }, head: { line: 13 } })).toEqual({ start: 12, end: 14 });
    expect(selectedLines({ anchor: { line: 13 }, head: { line: 11 } })).toEqual({ start: 12, end: 14 });
  });
});

describe("a selection in the preview", () => {
  it("names the lines of the block(s) it is in", () => {
    expect(spanOf([{ start: 3, end: 4 }])).toEqual({ start: 3, end: 4 });
    expect(spanOf([{ start: 8, end: 8 }, { start: 3, end: 4 }])).toEqual({ start: 3, end: 8 });
    expect(spanOf([])).toBeUndefined();
  });

  it("is said as Review names lines", () => {
    expect(whereOf(span(12, 12))).toBe("line 12");
    expect(whereOf(span(14, 12))).toBe("lines 12-14");
  });

  it("is quoted on one line, at most 160 characters", () => {
    expect(quoteOf("  at least\n once  ")).toBe("at least once");
    const long = quoteOf("y".repeat(400));
    expect(long.length).toBe(QUOTE_MAX);
    expect(long.endsWith("…")).toBe(true);
    expect(quoteOf(" \n ")).toBe("");
  });

  it("puts the quote before the note as a > line", () => {
    expect(withQuote(" Why five? ", "five tries")).toBe("> five tries\nWhy five?");
    expect(withQuote("Why five?")).toBe("Why five?");
  });
});

describe("the Editor's mark of commented lines", () => {
  const text = "a\nbb\ncc\ndd";
  it("ends at the next line's start, which leaves that line out", () => {
    expect(markRange(2, 3, text)).toEqual({ start: { line: 1, column: 0 }, end: { line: 3, column: 0 } });
  });
  it("ends the last line at its own end, and keeps a range past the text inside it", () => {
    expect(markRange(4, 4, text)).toEqual({ start: { line: 3, column: 0 }, end: { line: 3, column: 2 } });
    expect(markRange(3, 9, text)).toEqual({ start: { line: 2, column: 0 }, end: { line: 3, column: 2 } });
  });
});
