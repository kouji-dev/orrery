/** `from.ts`: what the host sent, mapped to what the design draws — as `from.rs` maps it. */

import { describe, expect, it } from "vitest";

import type { TurnView } from "@orrery/client";

import { plain } from "../src/cells";
import { argsSummary, dur, node, options, outcomeDetail, turn, withCursor } from "../src/from";

describe("from", () => {
  it("counts the options of an element a person chooses in", () => {
    expect(options("trust", {})).toBe(3);
    expect(options("trust", { options: ["a", "b"] })).toBe(2);
    expect(options("models", { groups: [{ models: [{}, {}] }, { models: [{}] }] })).toBe(3);
    expect(options("mcp", { servers: [{}] })).toBe(1);
    expect(options("banner", {})).toBeNull();
    expect(withCursor("trust", { path: "~" }, "2")).toEqual({ path: "~", selected: 2 });
    expect(withCursor("banner", { path: "~" }, "2")).toEqual({ path: "~" });
  });

  it("formats durations and outcomes", () => {
    expect(dur(400)).toBe("0.4s");
    expect(dur(65_000)).toBe("1m 5s");
    expect(outcomeDetail({ ms: 4000, tokens: 1234, micro_usd: 460000 }, 2)).toBe("4s · 2 tools · 1.2k tok · $0.46");
    expect(argsSummary(JSON.stringify({ b: 1, a: "x\ny" }))).toBe("x");
    expect(argsSummary('{"b":1}')).toBe('{"b":1}');
  });

  it("draws a turn: the prompt, the answer, the outcome", () => {
    const tv: TurnView = {
      id: "t",
      settled: true,
      cancelled: false,
      error: null,
      prompts: [],
      surfaces: [
        { id: "m", status: "done", kind: { t: "markdown", value: "hello", complete: true } },
        {
          id: "c",
          status: "done",
          kind: {
            t: "stack",
            dir: "column",
            collapsed: false,
            title: "Read",
            children: [{ kind: { t: "text", value: '{"path":"a.ts"}', style: "code" } }, { kind: { t: "text", value: "1\n2\n3\n4" } }],
          },
        },
      ],
    };
    const rows = turn(tv, { echo: "hi", outcome: true, local: () => ({ dur: "0.4s" }) }, 60, false).map((l) => plain(l).trimEnd());
    expect(rows[0]).toBe("> hi");
    expect(rows).toContain("● hello");
    expect(rows.some((r) => /^● Read a\.ts\s+0\.4s$/.test(r))).toBe(true);
    expect(rows).toContain("    +1 lines · ctrl+o");
    expect(rows[rows.length - 1]).toBe("✓ done · 1 tool");
  });

  it("draws an element node, and says so when its props do not fit", () => {
    const doc = {
      root: "r",
      nodes: {
        t: { type: "element", el: "trust", props: { path: "~/w" } },
        bad: { type: "element", el: "nope", props: {} },
      },
    } as never;
    expect(node(doc, "t", "1", 60, false).map((l) => plain(l))).toContain("  ❯ 2. Trust for this session only");
    expect(plain(node(doc, "bad", null, 60, true)[0]!)).toContain("[error]");
  });
});
