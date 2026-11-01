/**
 * The fixture runner's disk half: Node only, exported from `@getorrery/client/node`.
 */

import { readFileSync, readdirSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { type Scenario, parse } from "./conformance.js";

export * from "./conformance.js";

/** Where the fixtures live, relative to this package. */
export function fixturesDir(): string {
  return join(dirname(fileURLToPath(import.meta.url)), "../../conformance");
}

/** Load one scenario file. Throws naming the file and the line. */
export function load(path: string): Scenario {
  return parse(readFileSync(path, "utf8"), basename(path).replace(/\.jsonl$/, ""), path);
}

/** Load every `*.jsonl` scenario in a directory, sorted by name. */
export function loadAll(dir: string = fixturesDir()): Scenario[] {
  return readdirSync(dir)
    .filter((f) => f.endsWith(".jsonl"))
    .sort()
    .map((f) => load(join(dir, f)));
}
