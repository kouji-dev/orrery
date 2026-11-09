# @getorrery/bind

The binder of [decision 0122](../../docs/decisions/0122-a2ui-is-the-ui-format.md) for Ink and
the web shell: the Rust crate `harness/core/crates/orrery-bind` compiled to WebAssembly
([decision 0095](../../docs/decisions/0095-one-binder-in-rust.md)). There is one binder; this
package is a thin wrapper over its `wasm` feature (`orrery-bind/src/wasm.rs`), held to
[`clients/conformance/binding/`](../conformance/binding/README.md).

A surface is A2UI: its structure `{catalogId, components}` (flat components with ids, the one
called `root` drawn) and its data model. The binder resolves `@path`, `@call`, templates and
`Show` into the bound tree every client draws.

```ts
import { ready, action, bind, bindChecked, checkStructure, textForm, BindError } from "@getorrery/bind";

await ready();                                   // once, before the first bind
checkStructure(structure);                       // ids, children, the catalog, expressions; throws BindError {path, message}
const bound = bind(structure, data, { nowMs: Date.now() }); // null when the root is a hidden Show
const node = bindChecked(structure, data, { nowMs: Date.now() }); // + the typed catalog check: what a client draws
textForm(node);                                  // the plain text where nothing draws
const pressed = action(structure, typedData, node.action, null, { nowMs: Date.now() }); // {name, sourceComponentId, context}
```

Also `checkBound(bound)`, `text(structure, data, ctx)` (the text form in one call),
`matchPattern(pattern, value)` (a TextField's `validationRegexp`, whole value, `regex-lite`
syntax, no Unicode classes; throws `BindError` with the fix when it does not compile),
`catalog()` (our catalog in A2UI's format), `CATALOG_ID`, `CATALOG_IDS`, `MAX_DEPTH`,
`MAX_NODES`. `checkStructure(structure, catalogIds = CATALOG_IDS, limits?)` and
`bind(structure, data, {nowMs, limits?})` take `limits = {maxDepth: 64, maxNodes: 10000}` by
default (the host's `[limits]` keys).

## Build

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.122   # the exact wasm-bindgen in Cargo.lock
pnpm --filter @getorrery/bind build                  # writes wasm/
```

`scripts/build-wasm.mjs` runs `cargo rustc -p orrery-bind --features wasm --target
wasm32-unknown-unknown --crate-type cdylib` (into `CARGO_TARGET_DIR`, else cargo's default),
then `wasm-bindgen --target web`, then inlines the module as base64 in `wasm/bytes.js`. It fails
with the fix when the CLI version or the target is missing.

- **One build for Node and browsers.** `--target web` with the bytes inlined: `ready()` hands
  them to the glue, so nothing is fetched or read from disk, and an esbuild bundle (Ink's
  `dist/`) needs no file beside it. `--target nodejs` and `bundler` would each need a second
  build or a bundler plugin.
- **`wasm/` is not committed.** It is generated from the crate on every build, so it cannot go
  stale against it. Typechecking does not need it: the wrapper declares the glue's shape itself
  and imports it untyped, so `pnpm exec tsc --noEmit` here, in Ink and in chat passes on a fresh
  clone. Running (Ink, the tests) does.

## Limits

- **A Rust toolchain to build.** Any client build that runs this package needs
  `wasm32-unknown-unknown` and the matching `wasm-bindgen-cli` (decision 0095).
- **Async load, once.** Every function throws "not loaded yet" until `await ready()` resolves.
  A client starts it early and shows its loading state until then; Ink awaits it before its
  first draw. A failed load says to run the build.
- **Size.** The module is about 680 KB (`regex-lite` keeps `matchPattern` small), and a third more as base64 inside the
  JavaScript; it is compiled at every client start.
- **JSON across the boundary.** Every value is stringified in and parsed out: fine for
  panel-sized data, capped by `[limits] dataBytes`. Numbers past 2^53 lose precision (JSON in
  JavaScript is doubles).
- **`textForm` checks first.** It takes a bound tree and checks it against the typed catalog,
  so a tree from `bind` that is not a valid node throws a `BindError`; use `bindChecked`.
- **`CATALOG_IDS` is a copy** so it exists before `ready()`; a test holds it equal to the
  crate's.
- **Errors are thrown, never returned**, as `BindError {path, message}`; the path is into the
  structure, or into the bound tree from `checkBound`/`bindChecked`'s typed check.
- A client in a language with no WebAssembly runtime writes its own binder against the fixtures.
