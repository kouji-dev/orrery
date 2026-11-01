/**
 * Plan 36 task 7: the elements Ink's manifest says it draws are all drawn
 * (decision 0040 §5-6: first-party clients draw everything). A claim is proven
 * against the design's props fixtures, as ratatui's is.
 */

import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { ELEMENTS, render } from "@getorrery/cells";
import { describe, expect, it } from "vitest";

import { element } from "../src/catalog.js";
import { DRAWS } from "../src/draws.js";

const here = dirname(fileURLToPath(import.meta.url));
const manifest = readFileSync(join(here, "../orrery.toml"), "utf8");

// Every Tier 1 element is required (plan 36 scope change, 2026-09-30).
const REQUIRED = [
  "layout", "banner", "thread", "message", "dock", "input", "footer", "status", "fullscreen",
  "overlay", "consent", "trust", "toast", "retry", "update", "exit", "notify", "mode",
];

function draws(): string[] {
  const start = manifest.indexOf("draws = [");
  expect(start, "the manifest declares `draws`").toBeGreaterThanOrEqual(0);
  const rest = manifest.slice(start + "draws = [".length);
  return rest
    .slice(0, rest.indexOf("]"))
    .split(",")
    .map((s) => s.trim().replaceAll('"', ""))
    .filter((s) => s.length > 0);
}

describe("what Ink draws", () => {
  it("declares over HTTP exactly what its manifest says", () => {
    expect([...DRAWS]).toEqual(draws());
  });

  it("declares the full set", () => {
    const drawn = draws();
    for (const id of REQUIRED) {
      expect(drawn, `Ink's manifest lacks \`${id}\` in draws`).toContain(id);
    }
  });

  it("renders every claim from its fixture", () => {
    for (const id of draws()) {
      if (id === "layout" || id === "fullscreen" || id === "overlay") continue;
      const file = join(here, "../../conformance/design/props", `${id}.json`);
      const fixture = JSON.parse(readFileSync(file, "utf8")) as { base: unknown };
      // The catalog kinds new to the TUI and decision 0090's are Ink's own (`catalog.element`).
      const own = element(id, fixture.base, 60, false);
      if (own !== null) {
        expect(own.length, `\`${id}\` draws nothing from its fixture`).toBeGreaterThan(0);
        continue;
      }
      expect(ELEMENTS, `\`${id}\` is not an element the cells package draws`).toContain(id);
      expect(() => render(id, fixture.base, 60, false), `\`${id}\``).not.toThrow();
    }
  });
});
