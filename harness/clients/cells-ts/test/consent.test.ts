/** Plan 37 · the consent element: four answers and a countdown — as `cells/tests/consent.rs`. */

import { describe, expect, it } from "vitest";

import { type Item, plain } from "../src/cells";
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

const text = (v: ConsentView, w: number, mono: boolean): string =>
  consent(v, w, mono)
    .flatMap((i: Item) => (i.k === "line" ? [plain(i.line)] : []))
    .join("\n");

describe("the consent element", () => {
  it("shows the four answers and the countdown wide", () => {
    const t = text(view(42), 100, false);
    for (const word of ["y allow once", "a allow always", "n deny", "d deny always", "42 s left"]) expect(t).toContain(word);
  });

  it("stacks the answers narrow and puts the countdown last", () => {
    const t = text(view(7), 40, true);
    const rows = t.split("\n");
    expect(t).toContain("d deny always");
    expect(t).toContain("[permission]");
    expect(rows[rows.length - 2]).toContain("7 s left");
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
});
