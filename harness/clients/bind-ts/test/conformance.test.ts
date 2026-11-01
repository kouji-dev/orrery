// Every fixture in clients/conformance/binding/ binds to its `bound` tree or fails at its
// `error.path`, and gives its `text` form, through the WebAssembly build (decision 0095):
// the proof that it matches the orrery-bind crate. Needs `pnpm build` first.
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { beforeAll, describe, expect, it } from "vitest";
import { BindError, CATALOG_IDS, type Json, applyDefaults, bind, catalogIds, checkStructure, matchPattern, ready, text } from "../src/index.js";

const root = join(import.meta.dirname, "../../..");
const dir = join(root, "clients/conformance/binding");
const files = readdirSync(dir).filter((f) => f.endsWith(".json"));

beforeAll(() => ready());

describe("binding fixtures", () => {
  it("has the fixtures", () => expect(files.length).toBeGreaterThanOrEqual(20));

  for (const file of files) {
    it(file, () => {
      const f = JSON.parse(readFileSync(join(dir, file), "utf8"));
      const data: Json = f.schema ? applyDefaults(f.schema, f.data ?? null) : (f.data ?? null);
      const ctx = { nowMs: f.now ?? 0 };
      if (f.error) {
        let e: unknown;
        try { bind(f.structure, data, ctx); } catch (x) { e = x; }
        expect(e, "expected an error").toBeInstanceOf(BindError);
        expect((e as BindError).path).toBe(f.error.path);
      } else {
        expect(bind(f.structure, data, ctx)).toEqual(f.bound);
        if (f.text !== undefined) expect(text(f.structure, data, ctx)).toBe(f.text);
      }
    });
  }
});

describe("catalog ids", () => {
  it("equal the crate's", () => {
    expect([...CATALOG_IDS].sort()).toEqual(catalogIds().sort());
  });

  it("checkStructure refuses an unknown type at its path", () => {
    let e: unknown;
    try { checkStructure({ type: "row", children: [{ type: "nope" }] }); } catch (x) { e = x; }
    expect(e).toBeInstanceOf(BindError);
    expect((e as BindError).path).toBe("/children/0/type");
    expect(() => checkStructure({ type: "row", children: [{ type: "text", value: "x" }] })).not.toThrow();
  });

  it("refuses past the limits", () => {
    const deep = { type: "row", children: [{ type: "row", children: [{ type: "text", value: "x" }] }] };
    expect(() => checkStructure(deep, CATALOG_IDS, { maxDepth: 2, maxNodes: 100 })).toThrow(/deeper than 2/);
    expect(() => bind(deep, null, { nowMs: 0, limits: { maxDepth: 64, maxNodes: 2 } })).toThrow(/more than 2 nodes/);
  });
});

describe("matchPattern", () => {
  it("matches the whole value, in Rust regex syntax", () => {
    expect(matchPattern(String.raw`[A-Z]+-\d+`, "ENG-12")).toBe(true);
    expect(matchPattern("a", "ab")).toBe(false);
    expect(() => matchPattern("(", "x")).toThrow(/fix `pattern`/);
  });
});
