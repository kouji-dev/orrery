/** `from.ts`: what the host sent, mapped to what the design draws — as `from.rs` maps it. */

import { describe, expect, it } from "vitest";

import type { TurnView } from "@getorrery/client";

import { plain } from "../src/cells";
import { argsSummary, dur, foldMark, formView, mainArg, node, options, outcomeDetail, toolCall, toolName, turn, withCursor } from "../src/from";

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
    expect(rows.some((r) => r.includes("1") && r.startsWith("  ⎿"))).toBe(false); // folded: no output (decision 0024)
    expect(rows[rows.length - 1]).toBe("✓ done · 1 tool");
  });

  // Decision 0024: one row per call, the output only when opened.
  it("folds a call to one row with its main argument, and opens it whole", () => {
    expect(mainArg("builtin.bash", JSON.stringify({ command: "git diff --stat\nmore", timeout: 5 }))).toBe("git diff --stat");
    expect(mainArg("builtin.read", JSON.stringify({ limit: 3, path: "src/lib.rs" }))).toBe("src/lib.rs");
    expect(mainArg("builtin.glob", JSON.stringify({ max_results: 9, pattern: "**/*.rs" }))).toBe("**/*.rs");
    expect(mainArg("agents.spawn", JSON.stringify({ name: "code-reviewer", task: "review" }))).toBe("code-reviewer");
    expect(toolName("builtin.bash")).toBe("bash");
    const listing = Array.from({ length: 300 }, (_, i) => `file-${i}.rs`).join("\n");
    const children = [
      { kind: { t: "text" as const, value: '{"pattern":"**"}', style: "code" as const } },
      { kind: { t: "text" as const, value: listing } },
    ];
    const folded = toolCall("builtin.glob", "done", children, {}, 60, false).map((l) => plain(l).trimEnd());
    expect(folded).toHaveLength(1);
    expect(folded[0]!.startsWith("● glob **")).toBe(true);
    const opened = toolCall("builtin.glob", "done", children, { expanded: true }, 60, false).map((l) => plain(l));
    expect(opened.some((r) => r.includes('{"pattern":"**"}'))).toBe(true);
    expect(opened.some((r) => r.includes("file-299.rs"))).toBe(true);
    const tv: TurnView = {
      id: "t",
      settled: true,
      cancelled: false,
      error: null,
      prompts: [],
      surfaces: [{ id: "call-7", status: "done", kind: { t: "stack", dir: "column", collapsed: false, title: "builtin.glob", children } }],
    };
    const drawn = turn(tv, {}, 60, false);
    expect(drawn.map((l) => foldMark(l)).filter((x) => x !== null)).toEqual(["call-7"]);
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

// Decision 0020's `x-seed`: a pre-filled field shows its value while nothing
// is typed in it — that is what Enter keeps; typing replaces it.
describe("a pre-filled form field", () => {
  it("shows its value until something is typed", () => {
    const fields = [{ name: "name", label: "Name", kind: { t: "text" as const }, required: true, default: "personal-trainer" }];
    const at = (typed: string | null) => formView(fields, "Run", typed === null ? {} : { field: [0, typed] }).fields[0]!.value;
    expect(at("")).toBe("personal-trainer");
    expect(at(null)).toBe("personal-trainer");
    expect(at("coach")).toBe("coach");
  });
});
