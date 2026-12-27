/** Plan 37 · the consent element: four answers and a countdown — as `cells/tests/consent.rs`. run9 §11: rows, `more`, pairs. */

import { describe, expect, it } from "vitest";

import { type Item, chars, plain, requestRows, type Line } from "../src/cells";
import { type ConsentView, consent } from "../src/el/chrome";

const view = (seconds: number | null, queued = 0): ConsentView => ({
  tool: "builtin.write",
  command: "`write(./docs/**)` asks before `write(docs/a.md)`",
  detail: "~/w",
  choices: [
    { key: "y", label: "allow once" },
    { key: "a", label: "allow always" },
    { key: "n", label: "deny" },
    { key: "d", label: "deny always" },
    { key: "e", label: "explain" },
  ],
  state: "asking",
  selected: 0,
  queued,
  seconds,
});

// Eight short rows, the shape of a long command on screen.
const LONG = "set -e\ncd ~/northwind/payments\nmkdir -p out/reports\nnpm ci --no-audit\nnpm run build -- --prod\nnode scripts/seed.js \\\n  --env staging \\\n  --rows 500";

const text = (v: ConsentView, w: number, mono: boolean): string =>
  consent(v, w, mono)
    .flatMap((i: Item) => (i.k === "line" ? [plain(i.line)] : []))
    .join("\n");

/** The drawn rows, each as its runs (text and class). */
const drawn = (v: ConsentView, w: number): Line[] =>
  consent(v, w, false).flatMap((i: Item) => (i.k === "line" ? [i.line] : []));

const runOf = (rows: Line[], word: string): string | undefined => {
  for (const row of rows) for (const s of row) if (s.k === "t" && s.text === word) return s.cls;
  return undefined;
};

describe("the consent element", () => {
  it("shows the four answers and the countdown wide", () => {
    const t = text(view(42), 100, false);
    for (const word of ["y allow once", "a allow always", "n deny", "d deny always", "42 s left"]) expect(t).toContain(word);
  });

  it("pairs the answers narrow and puts the countdown last", () => {
    const t = text(view(7), 40, true);
    const rows = t.split("\n");
    expect(t).toContain("d deny always");
    expect(t).toContain("[permission]");
    expect(rows[rows.length - 2]).toContain("7 s left");
    const pair = (a: string, b: string) => rows.some((r) => r.includes(a) && r.includes(b));
    expect(pair("y allow once", "a allow always")).toBe(true);
    expect(pair("n deny", "d deny always")).toBe(true);
    expect(rows.some((r) => r.includes("e explain"))).toBe(true);
  });

  it("held says how to answer and where typing goes", () => {
    for (const [w, mono] of [[100, false], [40, true]] as const) {
      const t = text({ ...view(9), state: "held" }, w, mono);
      for (const word of ["tab answer", "or carry on", "9 s left"]) expect(t).toContain(word);
      expect(t).not.toContain("allow once");
    }
  });

  it("says queued beside the countdown", () => {
    expect(text(view(30, 2), 100, false)).toContain("30 s left · +2 queued");
  });

  it("draws no countdown without a deadline", () => {
    expect(text(view(null), 100, false)).not.toContain("s left");
  });

  it("draws the command in rows that join back to the text", () => {
    const cmd = 'npm test -- --grep "a  b" && echo   done';
    for (const w of [1, 2, 5, 9, 40, 100]) {
      const rows = requestRows(cmd, w);
      expect(rows.join("")).toBe(cmd);
      expect(rows.every((r) => chars(r) <= w)).toBe(true);
    }
    const t = text({ ...view(null), command: cmd }, 40, false);
    expect(t).not.toContain("…");
    for (const r of requestRows(cmd, 36)) expect(t).toContain(r);
  });
});

describe("requestRows", () => {
  it("breaks after the last space that fits, else at the cell limit", () => {
    expect(requestRows("aaa bbb ccc", 8)).toEqual(["aaa bbb ", "ccc"]);
    expect(requestRows("abcdefgh", 3)).toEqual(["abc", "def", "gh"]);
  });

  it("keeps a run of spaces whole, spread over the rows", () => {
    expect(requestRows("a      b", 3)).toEqual(["a  ", "   ", " b"]);
  });

  it("starts a row at a line break, and an empty line is an empty row", () => {
    expect(requestRows("one\r\ntwo\nthree\n\nfour", 80)).toEqual(["one", "two", "three", "", "four"]);
    expect(requestRows("", 10)).toEqual([""]);
    expect(requestRows("x", 0)).toEqual(["x"]);
  });

  it("counts a wide character two cells, and still advances at one", () => {
    expect(requestRows("漢字漢字", 4)).toEqual(["漢字", "漢字"]);
    expect(requestRows("漢字", 1)).toEqual(["漢", "字"]);
    expect(requestRows("ab漢c", 3)).toEqual(["ab", "漢c"]);
  });

  it("writes out a direction override and a zero-width space; a tab is a space", () => {
    expect(requestRows("a\u202eb\u200bc", 80)).toEqual(["a\\u{202e}b\\u{200b}c"]);
    expect(requestRows("a\u001b[2J", 80)).toEqual(["a\\u{1b}[2J"]);
    expect(requestRows("a\tb\rc", 80)).toEqual(["a b\\u{d}c"]);
  });

  it("keeps a joiner between two emoji only", () => {
    expect(requestRows("\u2764\ufe0f\u200d\u{1F525}\u3164", 80)).toEqual(["\u2764\\u{fe0f}\\u{200d}\u{1F525}\\u{3164}"]);
    expect(requestRows("a\u200db", 80)).toEqual(["a\\u{200d}b"]);
  });
});

describe("the more row", () => {
  const more = { first: 1, last: 8, total: 41, wait: true };

  it("says which rows are on screen, and dims y and a until the end", () => {
    const v = { ...view(null), command: LONG, more };
    const t = text(v, 80, false);
    expect(t).toContain("rows 1-8 of 41 · ↓ for the rest");
    expect(t.indexOf("set -e")).toBeLessThan(t.indexOf("rows 1-8"));
    const rows = drawn(v, 80);
    expect(runOf(rows, "y")).toBe("dd");
    expect(runOf(rows, "a")).toBe("dd");
    expect(runOf(rows, "n")).toBe("b");
    expect(t).not.toContain("❯");
  });

  it("says how to go back at the end, and answers once the end was seen", () => {
    const v = { ...view(null), command: LONG, more: { first: 34, last: 41, total: 41, wait: false } };
    expect(text(v, 80, false)).toContain("rows 34-41 of 41 · ↑ for the start");
    expect(runOf(drawn(v, 80), "y")).toBeDefined();
    expect(runOf(drawn(v, 80), "y")).not.toBe("dd");
  });

  it("shows a long command whole at 40 columns, two answers a row", () => {
    const v = { ...view(7), command: LONG, more: { first: 1, last: 8, total: 8, wait: true } };
    const t = text(v, 40, false);
    for (const r of requestRows(LONG, 36)) expect(t).toContain(r);
    expect(t).not.toContain("…");
    expect(t).toContain("rows 1-8 of 8 · ↑ for the start");
    const rows = t.split("\n");
    expect(rows.some((r) => r.includes("y allow once") && r.includes("a allow always"))).toBe(true);
    expect(rows.some((r) => r.includes("n deny") && r.includes("d deny always"))).toBe(true);
  });

  it("shows the command rows in the busy, held and blocked states too", () => {
    for (const state of ["busy", "held", "blocked"]) {
      const t = text({ ...view(null), command: LONG, more: { first: 1, last: 2, total: 9, wait: true }, state }, 40, true);
      expect(t, state).toContain("set -e");
      expect(t, state).toContain("rows 1-2 of 9");
    }
  });
});
