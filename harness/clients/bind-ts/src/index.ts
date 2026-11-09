// @getorrery/bind: the orrery-bind crate compiled to WebAssembly (decisions 0095, 0122), for Ink
// and the web shell: an A2UI surface ({catalogId, components}) and its data model in, the bound
// tree every client draws out. A thin wrapper: every call is JSON text in, JSON text out, through the crate's
// `wasm` module (harness/core/crates/orrery-bind/src/wasm.rs). Await `ready()` once first.

export type Json = null | boolean | number | string | Json[] | { [k: string]: Json };

/** Deepest structure accepted, in JSON levels (an object or array is one level each). */
export const MAX_DEPTH = 64;
/** Most nodes in one structure, and in one bound tree (after `each` expands). */
export const MAX_NODES = 10_000;

export interface Limits {
  maxDepth: number;
  maxNodes: number;
}

export interface BindCtx {
  /** "Now" in epoch ms, for `formatRelative`. An input so binding is deterministic. */
  nowMs: number;
  limits?: Limits;
}

/** Our catalog's components (decision 0123), as `orrery_proto::catalog::CATALOG_IDS`; a test
 * holds the two equal. Kept here so it is there before `ready()`. */
export const CATALOG_IDS: readonly string[] = [
  "Row", "Column", "Card", "Tabs", "Collapsible", "Divider", "Show",
  "Text", "Heading", "Link", "Badge", "Callout", "KeyValue", "Code", "Markdown",
  "Table", "List", "Tree", "Stream", "Chart", "Stat", "Task",
  "Button", "TextField", "CheckBox", "ChoicePicker", "Question", "Progress",
  "Image", "Raster",
  "Files", "Diff", "Command",
];

/** Our catalog's id, the `catalogId` of every surface written for it. */
export const CATALOG_ID = "https://getorrery.dev/a2ui/catalog/v1.json";

/** A press resolved (decision 0122 §1): what the client sends the host. */
export interface Pressed {
  name: string;
  sourceComponentId: string;
  context: Json;
}

/** A refused structure or a binding the data cannot satisfy. `path` is a JSON Pointer into
 * the structure (`""` is the root), or into the bound tree from `checkBound`; `message` says
 * the fix. */
export class BindError extends Error {
  constructor(readonly path: string, message: string) {
    super(message);
    this.name = "BindError";
  }
  override toString(): string {
    return `${this.path || "(root)"}: ${this.message}`;
  }
}

/** The wasm-bindgen exports of orrery-bind's `wasm` module. */
interface Glue {
  default(init: { module_or_path: Uint8Array }): Promise<unknown>;
  bind(structure: string, data: string, ctx: string): string;
  bindChecked(structure: string, data: string, ctx: string): string;
  checkStructure(structure: string, catalogIds: string, limits: string): string;
  checkBound(bound: string): string;
  action(structure: string, data: string, handle: string, value: string, ctx: string): string;
  catalog(): string;
  text(structure: string, data: string, ctx: string): string;
  textForm(bound: string): string;
  catalogIds(): string;
  matchPattern(pattern: string, value: string): string;
}

let glue: Glue | null = null;
let loading: Promise<void> | null = null;

/** Load the WebAssembly module, once; later calls return the same promise. Every other
 * function throws until it resolves. The module is inlined (base64), so nothing is fetched or
 * read from disk: the same call works in Node, a browser and an esbuild bundle. */
export function ready(): Promise<void> {
  loading ??= (async () => {
    // `as string`: tsc leaves the module untyped (it is generated, `pnpm build`), while
    // esbuild and vite strip the cast and bundle the literal path.
    const g = (await import("../wasm/orrery_bind.js" as string)) as Glue;
    const { default: b64 } = (await import("../wasm/bytes.js" as string)) as { default: string };
    await g.default({ module_or_path: Uint8Array.from(atob(b64), (c) => c.charCodeAt(0)) });
    glue = g;
  })().catch((e: unknown) => {
    loading = null;
    throw new Error(`@getorrery/bind: the WebAssembly binder did not load (${String(e)}); run \`pnpm --filter @getorrery/bind build\``);
  });
  return loading;
}

function call(f: (g: Glue) => string): Json {
  if (!glue) throw new Error("@getorrery/bind: not loaded yet; `await ready()` once before the first bind");
  const out = JSON.parse(f(glue)) as { ok: Json } | { err: { path: string; message: string } };
  if ("err" in out) throw new BindError(out.err.path, out.err.message);
  return out.ok;
}

const s = JSON.stringify;
const ctxJson = (ctx: BindCtx) => s({ nowMs: ctx.nowMs, limits: ctx.limits ?? null });

/** Check a structure: every node's `type` is in `catalogIds`, `children` are node arrays,
 * bindings are well formed. Throws `BindError`. */
export function checkStructure(structure: Json, catalogIds: readonly string[] = CATALOG_IDS, limits?: Limits): void {
  call((g) => g.checkStructure(s(structure), s(catalogIds), s(limits ?? null)));
}

/** Bind `structure` to `data` (shape checked, not the catalog). `null` when the root is hidden. */
export function bind(structure: Json, data: Json, ctx: BindCtx): Json {
  return call((g) => g.bind(s(structure), s(data ?? null), ctxJson(ctx)));
}

/** `checkStructure`, `bind`, then `checkBound`: the typed node a client draws, `null` when hidden. */
export function bindChecked(structure: Json, data: Json, ctx: BindCtx): Json {
  return call((g) => g.bindChecked(s(structure), s(data ?? null), ctxJson(ctx)));
}

/** Check a bound tree against the typed catalog; returns it re-serialized. Path is into the bound tree. */
export function checkBound(bound: Json): Json {
  return call((g) => g.checkBound(s(bound)));
}

/** Resolve the press of `handle` (what the bound tree carries in `action`/`rowAction`) against
 * `data` as it is now, typed values laid over it; `value` is what was chosen (`null` for a
 * press). Throws `BindError` when the handle names no component with an action. */
export function action(structure: Json, data: Json, handle: string, value: Json, ctx: BindCtx): Pressed {
  return call((g) => g.action(s(structure), s(data ?? null), handle, s(value ?? null), ctxJson(ctx))) as unknown as Pressed;
}

/** Our catalog in A2UI's catalog format, generated from the types. */
export function catalog(): Json {
  return call((g) => g.catalog());
}

/** The text form (decision 0086) of `bindChecked`'s node; `""` when hidden. */
export function text(structure: Json, data: Json, ctx: BindCtx): string {
  return call((g) => g.text(s(structure), s(data ?? null), ctxJson(ctx))) as string;
}

/** The text form of an already bound tree (checked against the catalog first); `""` for `null`. */
export function textForm(bound: Json): string {
  return call((g) => g.textForm(s(bound))) as string;
}

/** The crate's catalog ids, for the test that holds `CATALOG_IDS` to it. */
export function catalogIds(): string[] {
  return call((g) => g.catalogIds()) as string[];
}

/** Whether `value` matches a TextField's `validationRegexp` whole, as HTML's (Rust `regex` syntax, so
 * every client agrees). Throws `BindError` with the fix when the pattern does not compile. */
export function matchPattern(pattern: string, value: string): boolean {
  return call((g) => g.matchPattern(pattern, value)) as boolean;
}
