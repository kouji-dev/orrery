# Plan 54 · Views in Rust: WebAssembly components drawn by the ADE

**Status.** Written and built 2026-11-22: R1–R4 done; `conpty/ade.py` 47/47 on Windows.
**Goal.** An author writes a view in Rust with the `orrery-view` crate, links its folder with `orrery ext dev`, and
sees it beside an agent in the ADE, reloading on save, with the same calls, places and rules as a JSX view.
**Covers.** Decision [0157](../decisions/0157-a-view-may-be-written-in-rust.md), on decisions 0142, 0143, 0147,
0150, 0151. The contract: `harness/core/crates/orrery-wit/wit/orrery-view.wit` (frozen; a change is a major
version of `orrery:view`).

## Steps

### R1 · The guest SDK (owner: `harness/core/crates/orrery-view` (new), `harness/extensions/examples/changes-rs` (new))

- [x] R1.1 `orrery-view`: bindings to `orrery:view` (wit-bindgen, the workspace's version), a safe API mirroring
  `@getorrery/app` (`state()`, `run`, `open_tab`, `command`, `bind_key`, `exec`, `read_text_file`,
  `write_text_file`, `list_dir`, `watch`, `unwatch`, `call`, `shared`, `set_shared`, `notify`, `log`) returning
  `Outcome<T>` (`Ok`, `Refused { why, fix }`, `Error`), builders for the nsh components (`view()`, `text()`,
  `list()`, `button()`, `input()`, …, `.style(json!)`, `.on("press", "save")`, `.key(..)`, `.child(..)`), and a
  `View` trait (`init`, `render`, `handle`) with an `export_view!` macro. Native unit tests for the tree builder and
  the outcome parsing (they run without wasm).
- [x] R1.2 `examples/changes-rs`: the Changes example in Rust (same `orrery.toml` shape, `[surface.panel] entry =
  "views/panel.wasm"`, `rust = "."`), parsing `git status --porcelain=v1 -z` and `git diff --numstat -z` in Rust;
  built with `cargo build --target wasm32-wasip2 --release`; its parser unit-tested natively. On the desktop it now
  draws the TypeScript dialog's whole UI and actions (`src/desktop.rs`, the port of `views/desktop.tsx`).

### R2 · The host in the ADE (owner: `harness/clients/app/src/wasm_views.rs` (new), `ui/tree.tsx` (new), the view loading in `views.rs`/`host.rs`)

- [x] R2.1 Load a `.wasm` entry with wasmtime and `orrery-host-wasm`'s engine settings (memory, epoch deadline per
  call, no preopens); one instance and one thread per view.
- [x] R2.2 Answer every `app` import through the same bridge the JSX views use (`view.*`, `view.call`, `run`,
  `open-tab`, `shared`, `notify`), with the extension and surface ids filled in by the host; machine calls block the
  view's thread until the node answers (30 s cap).
- [x] R2.3 `ui/tree.tsx`: draws a `tree` with the nsh components by name (the `@getorrery/app/ui` set), wires `on`
  to `handle`, keeps keys stable; an unknown component draws its text and a note.
- [x] R2.4 Errors (a trap, a deadline, a bad tree) show in the view's block with what to do; the tabs keep working.
  A linked view reloads when its `.wasm` changes, keeping the last good one.
- [x] R2.5 Headless tests with a small guest built in the test from a fixture crate: draws, a press reaches `handle`,
  an `exec` refused shows why and fix, a trap shows in the block.

### R3 · Manifest, build and docs (owner: `orrery-ext-api` (entry `.wasm`, `rust`), `orrery-cli-core` (`ext dev`, `ext new`), `xtask`, `docs-site`)

- [x] R3.1 `[surface.<id>] entry` accepts `.wasm`; `rust = "<crate dir>"` names the crate that builds it; refusals
  with the fix (missing target, build failed, entry not built).
- [x] R3.2 `orrery ext dev` builds a Rust view (`cargo build --target wasm32-wasip2 --release`, copying the `.wasm`
  to `entry`) at link time and on every save; a failed build keeps the last good `.wasm` and prints the compiler's
  error with the fix.
- [x] R3.3 `orrery ext new <name> --view rust` scaffolds a Rust view (and `--view tsx` the JSX one).
- [x] R3.4 The release packages a view's built `.wasm` (staging copies `views/`), and `orrery-view` joins the SDK
  crates published with each release.
- [x] R3.5 Docs: `docs-site/extend/views.md` gains "In Rust" (the crate, a first view, the dev loop, the
  differences from JSX, Limits); `reference/cli.md` (`ext new --view`); the decision's row in `vision.md` §5.

### R4 · End to end (the main session)

- [x] R4.1 Every crate's tests; the examples build for `wasm32-wasip2`.
- [x] R4.2 `conpty/ade.py` gains a Rust view: `orrery ext dev examples/changes-rs` builds and links it, and the ADE
  shows the workspace's change in it, as it does for the JSX Changes.

## Risks

- **wasmtime in the app** adds to the binary's size and start time; measured in R4 and noted on the docs page.
- **Blocking calls** keep a slow view's thread busy; each view has its own, so the shell never waits for one.
- **The tree is sent whole** after each change; a view with thousands of rows may need paging (noted in Limits).
