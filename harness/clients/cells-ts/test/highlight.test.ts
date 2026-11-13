/** `el/highlight.ts` against the cases `el/highlight.rs` runs: `harness/clients/conformance/highlight.json`. */

import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

import type { Line } from "../src/cells";
import { type HlState, highlight } from "../src/el/highlight";
import { render } from "../src/el/markdown";

interface Case {
  name: string;
  lang: string;
  mono?: boolean;
  lines: string[];
  want: [string, string][][];
}

const FIXTURE = join(dirname(fileURLToPath(import.meta.url)), "../../conformance/highlight.json");
const CASES = (JSON.parse(readFileSync(FIXTURE, "utf8")) as { cases: Case[] }).cases;

const runs = (l: Line): [string, string][] => l.flatMap((s) => (s.k === "t" ? [[s.text, s.cls] as [string, string]] : []));

describe("highlight", () => {
  for (const c of CASES) {
    it(c.name, () => {
      expect(c.lines).toHaveLength(c.want.length);
      let st: HlState = null;
      c.lines.forEach((line, i) => {
        const [got, next] = highlight(c.lang, line, st, c.mono ?? false);
        st = next;
        expect(runs(got), line).toEqual(c.want[i]);
      });
    });
  }

  it("leaves a line with nothing to colour as one run", () => {
    expect(runs(highlight("rust", "a + b - c", null, false)[0])).toEqual([["a + b - c", "i"]]);
  });

  it("colours a tagged fence and leaves an untagged one as it was", () => {
    const o = render("```rs\nlet a = 1;\n```\n```\nlet a = 1;\n```", 40, false, false, null);
    expect(runs(o[1])).toEqual([["│ ", "dd"], ["let", "ck"], [" a = ", "i"], ["1", "cn"], [";", "i"]]);
    expect(runs(o[4])).toEqual([["│ ", "dd"], ["let a = 1;", "i"]]);
  });

  it("carries a fence's open comment line to line", () => {
    const o = render("```ts\n/* a\nb */ x\n```", 40, false, false, null);
    expect(runs(o[2])[1]).toEqual(["b */", "cc"]);
  });
});
