// Every fixture in clients/conformance/binding/ binds to its `bound` tree or fails at its
// `error.path`, and gives its `text` form, through the WebAssembly build (decision 0095):
// the proof that it matches the orrery-bind crate. Needs `pnpm build` first.
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { beforeAll, describe, expect, it } from "vitest";
import { BindError, CATALOG_ID, CATALOG_IDS, type Json, action, bind, catalog, catalogIds, checkStructure, matchPattern, ready, text } from "../src/index.js";

const root = join(import.meta.dirname, "../../..");
const dir = join(root, "clients/conformance/binding");
const files = readdirSync(dir).filter((f) => f.endsWith(".json"));

beforeAll(() => ready());

describe("binding fixtures", () => {
  it("has the fixtures", () => expect(files.length).toBeGreaterThanOrEqual(20));

  for (const file of files) {
    it(file, () => {
      const f = JSON.parse(readFileSync(join(dir, file), "utf8"));
      const data: Json = f.data ?? null;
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
      if (f.press) expect(action(f.structure, data, f.press.handle, f.press.value, ctx)).toEqual(f.press.pressed);
    });
  }
});

describe("catalog ids", () => {
  it("equal the crate's", () => {
    expect([...CATALOG_IDS].sort()).toEqual(catalogIds().sort());
  });

  it("checkStructure refuses an unknown component at its path", () => {
    const surf = (component: string): Json => ({ catalogId: CATALOG_ID, components: [
      { id: "root", component: "Row", children: ["t"] }, { id: "t", component, text: "x" }] });
    let e: unknown;
    try { checkStructure(surf("Nope")); } catch (x) { e = x; }
    expect(e).toBeInstanceOf(BindError);
    expect((e as BindError).path).toBe("/components/1/component");
    expect(() => checkStructure(surf("Text"))).not.toThrow();
  });

  it("refuses past the limits", () => {
    const many: Json = { catalogId: CATALOG_ID, components: [
      { id: "root", component: "Column", children: { componentId: "t", path: "/xs" } }, { id: "t", component: "Text", text: "x" }] };
    expect(() => bind(many, { xs: [1, 2, 3] }, { nowMs: 0, limits: { maxDepth: 64, maxNodes: 2 } })).toThrow(/more than 2 nodes/);
  });

  it("gives the catalog in A2UI's format", () => {
    const c = catalog() as { catalogId: string; components: Record<string, unknown> };
    expect(c.catalogId).toBe(CATALOG_ID);
    expect(Object.keys(c.components).sort()).toEqual([...CATALOG_IDS].sort());
  });
});

describe("matchPattern", () => {
  it("matches the whole value, in Rust regex syntax", () => {
    expect(matchPattern(String.raw`[A-Z]+-\d+`, "ENG-12")).toBe(true);
    expect(matchPattern("a", "ab")).toBe(false);
    expect(() => matchPattern("(", "x")).toThrow(/validationRegexp/);
  });
});
