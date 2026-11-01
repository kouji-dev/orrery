# 0095 · One binder, in Rust, for every first-party client

**Status.** accepted · 2026-10-31 (the user, in session)
**Date.** 2026-10-31
**Amends.** decision [0092](0092-components-are-structures-bound-to-data.md) §5 (one binder in
Rust and one in TypeScript, held to the same fixtures).

## Context

- Decision 0092 has each client bind a structure to its data, with a Rust binder (the host,
  ratatui) and a TypeScript binder (Ink, the web shell) held to shared fixtures.
- Building both showed the cost at once: the TypeScript text form of a `chart` gave its title
  where the Rust one gives its values. The fixtures had not covered it. Two binders drift wherever
  the fixtures are thin, and every change to the binding language is made twice.
- The binder is a pure function (structure, data, clock → bound tree, check, text form), with no
  I/O and no drawing. Such a function compiles to WebAssembly and runs the same in Node and in a
  browser.

## Decision

1. **`orrery-bind` is the only binder.** The host and ratatui use the crate. Ink and the web shell
   use the same crate compiled to WebAssembly, published as `@orrery/bind`. Binding, the typed
   check against the catalog and the text form all come from it.
2. **The client still binds** (0092 §5 stands): the data travels as AG-UI shared state and each
   client binds it; nothing moves to the host.
3. **The fixtures stay the contract** (`clients/conformance/binding/`). They prove the WebAssembly
   build matches the crate, and they are what a person's own client in another language is held
   to: that person writes their own binder against them, or loads the WebAssembly module from
   their language's runtime.
4. **This is not UI code from another language.** Decision 0091 gives up running UI code from
   another language inside a client (WebAssembly views); `@orrery/bind` is our own binder, built
   with each release, and draws nothing.

## Consequences

- `orrery-bind` gains a `wasm` build (wasm-bindgen), with a thin JSON-in, JSON-out surface.
- The TypeScript binder (`harness/clients/bind-ts`) is replaced by the WebAssembly package under the
  same name; Ink and the web shell keep their imports.
- Drawbacks:
  - The TypeScript build needs a Rust toolchain with the `wasm32-unknown-unknown` target and
    `wasm-bindgen`.
  - The module is a few hundred kilobytes and is loaded once, asynchronously, before the first
    component is drawn; a client shows its loading state until then.
  - Every value crosses the JavaScript–WebAssembly boundary as JSON text: fine for panel-sized
    data, capped by `[limits] dataBytes`.
  - A client in a language with no WebAssembly runtime still writes its own binder.
