/**
 * Task 7: the same fixtures the Rust SDK runs, and the third-party proof.
 *
 * The files are `harness/clients/conformance/*.jsonl` — literally the ones
 * `clients/sdk-rs/tests/conformance.rs` replays. A scenario only one language
 * checks has stopped being a contract.
 *
 * The second half is mechanical rather than rhetorical: this package's
 * manifest may name nothing from the harness but the published packages
 * (`@getorrery/client`, `@getorrery/protocol`, the two drawing libraries a
 * client draws with: `@getorrery/cells`, `@getorrery/anim`, and the binder,
 * `@getorrery/bind`), and no file here may
 * reach outside the package with a relative import.
 */

import { readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { render } from "ink-testing-library";
import { describe, expect, it } from "vitest";

import { conformance } from "@getorrery/client/node";

import * as catalog from "../src/catalog.js";
import { dataAt, foldData } from "../src/data.js";
import { Screen } from "../src/screen.js";
import { Turn } from "../src/turn.js";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..");
const scenarios = conformance.loadAll();

/** What a client may name from the harness: the SDK, the wire types, and the two drawing libraries (decisions 0007, 0043). */
const PUBLISHED = ["@getorrery/anim", "@getorrery/bind", "@getorrery/cells", "@getorrery/client", "@getorrery/protocol", "@getorrery/styles"];

describe("the conformance fixtures", () => {
  it("are the same files the Rust SDK runs", () => {
    expect(conformance.fixturesDir().replaceAll("\\", "/")).toContain("clients/conformance");
    // The same count the Rust clients assert, from the same named constant:
    // a floor of its own here is how six fixtures could be deleted and only
    // the ratatui suite would notice.
    expect(scenarios.length).toBe(conformance.SCENARIO_COUNT);
  });

  for (const scenario of scenarios) {
    it(`${scenario.name}: the store agrees at every checkpoint, then draws`, () => {
      // Data first.
      for (const { index, actual, expected } of conformance.checkpoints(scenario)) {
        expect(actual, `${scenario.name} checkpoint ${index}`).toEqual(expected);
      }

      // Pixels second: the whole transcript, drawn, snapshotted.
      const store = conformance.replay(scenario);
      const ui = render(
        <>
          {store.state().turns.map((turn) => (
            <Turn key={turn.id} turn={turn} width={72} />
          ))}
        </>,
      );
      const frame = ui.lastFrame() ?? "";
      expect(frame).not.toContain("[no renderer for");
      expect(frame).toMatchSnapshot();
      ui.unmount();

      // A catalog scenario (plan 42): every component node in it binds its
      // own `/data`, folded from the same frames, and draws.
      const doc = store.ui();
      const data = {};
      for (const step of scenario.steps) if (step.kind === "event") foldData(data, step.frame);
      for (const [id, node] of Object.entries(doc?.nodes ?? {})) {
        if (node.type !== "component") continue;
        const values = dataAt(data, node.data);
        const rows = Screen.text(catalog.componentLines(catalog.bound(doc!, node.component, values, 0), node.component, {}, false, 80, false));
        expect(rows, `${scenario.name} ${id}`).not.toMatch(/refused|loading/);
        expect(rows.length, `${scenario.name} ${id} draws`).toBeGreaterThan(0);
      }
    });
  }
});

/** Every `.ts`/`.tsx` file under `src`. */
function sources(dir: string): string[] {
  return readdirSync(dir).flatMap((entry) => {
    const path = join(dir, entry);
    if (statSync(path).isDirectory()) return sources(path);
    return /\.tsx?$/.test(entry) ? [path] : [];
  });
}

describe("the third-party proof", () => {
  const manifest = JSON.parse(readFileSync(join(root, "package.json"), "utf8")) as {
    dependencies?: Record<string, string>;
    devDependencies?: Record<string, string>;
  };

  it("depends on nothing from the harness but the published packages", () => {
    const all = { ...manifest.dependencies, ...manifest.devDependencies };
    const ours = Object.keys(all).filter((name) => name.startsWith("@getorrery/"));
    expect(ours.sort()).toEqual(PUBLISHED);
    // And nothing else is wired in by path: a `file:` or `link:` range would
    // be a private path with a public name.
    for (const [name, range] of Object.entries(all)) {
      if (name.startsWith("@getorrery/")) continue;
      expect(range, `${name} is not a registry dependency`).not.toMatch(/^(file:|link:|workspace:)/);
    }
  });

  it("imports nothing from outside the package", () => {
    for (const file of sources(join(root, "src"))) {
      // Comments out first: a usage example in a doc comment is not an import.
      const text = readFileSync(file, "utf8").replace(/\/\*[\s\S]*?\*\//g, "").replace(/^\s*\/\/.*$/gm, "");
      for (const match of text.matchAll(/from\s+"([^"]+)"/g)) {
        const specifier = match[1]!;
        expect(specifier, `${file} reaches outside the package`).not.toMatch(/^\.\.\/\.\./);
        if (specifier.startsWith("@getorrery/")) {
          expect(
            PUBLISHED.includes(specifier) || specifier.startsWith("@getorrery/protocol/") || specifier.startsWith("@getorrery/styles/") || specifier.startsWith("@getorrery/styles/") || specifier === "@getorrery/client/node",
            `${file} imports ${specifier}`,
          ).toBe(true);
        }
      }
    }
  });
});
