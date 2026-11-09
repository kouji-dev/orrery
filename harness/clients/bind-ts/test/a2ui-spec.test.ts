// Our A2UI against A2UI's own TypeScript library (`@a2ui/web_core`, v1.0): the catalog
// `cargo xtask typegen` writes loads as a v1.0 catalog, and every surface we ship (the
// conformance fixtures, the mod examples) passes its message schema and its
// component validator against that catalog. Our types stay ours (decision 0122); this
// is the check that they still say what A2UI says.
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { AgentToRendererMessageSchema, Catalog, ComponentDefinitionSchema, FunctionDefinitionSchema, PayloadValidator, STRICT_VALIDATION } from "@a2ui/web_core/v1_0";
import { describe, expect, it } from "vitest";

const root = join(import.meta.dirname, "../../..");
const read = (p: string) => JSON.parse(readFileSync(join(root, p), "utf8"));
const doc = read("protocol/a2ui-catalog.json");

type Comp = { id: string; component: string; metadata?: { extensions?: { dev_getorrery?: { fallback?: unknown } } } };

/** Our own extension for a component outside the catalog (decision 0123): A2UI's strict check refuses it by design. */
const outside = (c: Comp) => c.metadata?.extensions?.dev_getorrery?.fallback !== undefined;

function check(name: string, surface: { catalogId: string; components: Comp[]; dataModel?: unknown }) {
  const msg = { version: "1.0", createSurface: { surfaceId: name, ...surface } };
  const env = AgentToRendererMessageSchema.safeParse(msg);
  expect(env.success, env.success ? "" : JSON.stringify(env.error.issues)).toBe(true);
  const v = new PayloadValidator(Catalog.fromJson(doc), STRICT_VALIDATION);
  for (const c of surface.components) if (!outside(c)) expect(() => v.validateComponent(c), `${name}#${c.id}`).not.toThrow();
}

describe("our catalog, as A2UI v1.0 reads it", () => {
  it("is a v1.0 catalog definition", () => {
    expect(doc.protocolVersion).toBe("1.0");
    expect(Catalog.fromJson(doc)).toBeTruthy();
  });

  it("defines every component and function the way v1.0 does", () => {
    for (const [n, d] of Object.entries(doc.components)) expect(ComponentDefinitionSchema.safeParse(d).success, n).toBe(true);
    for (const [n, d] of Object.entries(doc.functions)) {
      const r = FunctionDefinitionSchema.safeParse(d);
      expect(r.success, `${n}: ${r.success ? "" : JSON.stringify(r.error.issues)}`).toBe(true);
    }
  });
});

describe("what we ship passes A2UI's validator", () => {
  const dir = "clients/conformance/binding";
  for (const file of readdirSync(join(root, dir)).filter((f) => f.endsWith(".json"))) {
    const f = read(`${dir}/${file}`);
    // A fixture of a refused surface is refused by our binder; A2UI's checks differ in kind.
    if (f.error) continue;
    it(`fixture ${file}`, () => check(f.name, f.structure));
  }

  for (const mod of ["extensions/examples/pr-board/pr_board.json", "extensions/examples/pr-board/exit_code.json", "extensions/examples/ci-watch-toml/ci.json"]) {
    it(mod, () => {
      const m = read(mod);
      check(m.a2ui.createSurface.surfaceId, m.a2ui.createSurface);
    });
  }

  it("a secret TextField (decision 0127) is still A2UI v1.0: the mark rides in metadata", () => {
    check("key", { catalogId: doc.catalogId, components: [
      { id: "root", component: "TextField", label: "API key", value: { "@path": "/key" }, metadata: { extensions: { dev_getorrery: { secret: true } } } } as Comp] });
  });

  it("refuses a component outside the catalog", () => {
    const v = new PayloadValidator(Catalog.fromJson(doc), STRICT_VALIDATION);
    expect(() => v.validateComponent({ id: "root", component: "Modal" })).toThrow(/Modal/);
  });
});
