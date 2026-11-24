# 0157 · A view may be written in Rust, as a WebAssembly component

**Status.** accepted · 2026-11-22 (the user, in session: "write extensions for the ADE in Rust, but also comparable
as in TSX … choose between TypeScript and Rust")
**Date.** 2026-11-22
**Amends.** decision [0142](0142-an-extension-view-draws-and-runs-its-logic.md) §1 and Limits ("views are JSX
only") and its open question; decision [0143](0143-the-client-runtime-getorrery-app.md) §6 (a Rust SDK beside the
npm package)

## Context

- A view (decision 0142) is JSX, run in a QuickJS VM. An author whose view parses a large diff, indexes a folder or
  searches a big file pays JavaScript's cost for it.
- The harness already runs Rust extensions compiled to WebAssembly in a real sandbox (`orrery-host-wasm`: wasmtime,
  memory limits, epoch deadlines, no WASI preopens, every capability an import the host checks).

## Decision

1. **A view's `entry` may be a WebAssembly component** (`views/panel.wasm`) built for `wasm32-wasip2` against the
   WIT world `orrery:view` (`harness/core/crates/orrery-wit/wit/orrery-view.wit`). A JSX entry and a `.wasm` entry
   are the same kind of view: same places, same manifest, same consent.
2. **Rust views use the `orrery-view` crate**: the calls of `@getorrery/app` (state, `run`, `open_tab`, `command`,
   key bindings, `exec`, `read_text_file`, `write_text_file`, `list_dir`, `watch`, `call`, `shared`, `notify`) and
   builders for the nsh components `@getorrery/app/ui` exports. It is published with the other SDK crates.
3. **The ADE runs it in wasmtime with `orrery-host-wasm`'s limits**: no file, network or process access of its own;
   every call goes through the node and its policy, with the extension and surface ids filled in by the host.
4. **The view answers `render` with a tree of nsh components by name; the ADE draws it with nsh** and reports input
   back through `handle`. A component the ADE does not draw shows its text and a note.
5. **`orrery ext dev` builds a Rust view**: a surface may name its crate (`rust = "views/panel"`); the link builds it
   for `wasm32-wasip2` and rebuilds and reloads it on save, keeping the last good one when a build fails.
6. **Choose by the work, not by the look:** both draw the same components. Rust for heavy logic; JSX for the rest.

## Consequences

- Plan [54](../plans/54-views-in-rust.md) builds it.
- The app embeds wasmtime (already a workspace dependency).

**Limits.**
- A Rust view sends its whole tree after each change; the ADE diffs it. A very large view redraws more than a JSX
  view, whose signals update one node.
- A Rust view cannot bring a native widget of its own: only the components `@getorrery/app/ui` names.
- Each call to the node blocks the view until it answers (at most 30 s); a view that wants to stay responsive does
  less per event.
- An author installs the `wasm32-wasip2` target (`rustup target add wasm32-wasip2`).

## Open questions

- None.
