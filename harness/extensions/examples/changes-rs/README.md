# `changes-rs`

The [`changes`](../changes) view written in Rust with the `orrery-view` crate (plan 54, step R1.2): the focused
agent's folder in the right pane, staged and unstaged files with their `+8 -3` line counts, as a tree of folders (the
default) or a flat list of paths: `t`, or a click on ` Tree  Flat `, switches. The header names the branch and the file
count. `↑`/`↓` moves through the unstaged rows, `s` stages the selected file (`git add -- <path>`), `enter` opens the
selected file or folds the selected folder, a click folds a folder or picks a file and a second click on it opens it,
`r` reads again. It reads again by itself when the folder changes. It draws the same components with the same props
as the JSX view (`Row`'s `indent`, `glyph`, `glyphTone`, `text`, `bold`, `quiet`, `selected`, `trailing`).

- `src/lib.rs`: the view (`View`: `init`, `render`, `handle`), exported with `orrery_view::export_view!`.
- `src/changes.rs`: parsing `git status --porcelain=v1 -z` and `git diff [--cached] --numstat -z`, the port of
  `../changes/views/changes.ts`, and its tests.
- `views/panel.wasm`: the built component, the surface's `entry`. Not checked in: `orrery ext dev` builds it (the
  manifest's `rust = "."`) at link time and on every save.

```bash
orrery ext dev harness/extensions/examples/changes-rs     # build, link; save a file and the panel reloads
cargo test                                                # the parser, natively
cargo build --target wasm32-wasip2 --release              # by hand: then copy
                                                          # target/wasm32-wasip2/release/changes_rs.wasm to views/panel.wasm
```

## Limits

- Stages whole files only; no hunks, no unstage. `s` on a folder does nothing.
- Tree or flat, and which folders are folded, last as long as the view: a new panel opens as a tree, every folder
  open. There is no setting for it.
- `enter` acts on the selected unstaged row only; staged rows have no selection: a staged folder folds by a click,
  a staged file opens by a second click.
- Opening runs the shell's `open-file`, which the Files extension answers: without it, the panel notifies why and the
  fix. A deleted file opens too: Files shows what was removed.
- An agent in a subfolder of its repository works: the root (`git rev-parse --show-toplevel`) is read once per
  folder, files open from it and `git add` runs there. If that read fails, the agent's folder stands in for it.
- The branch is one more git read per refresh (two on a detached HEAD).
- Every watch event reads the folder again (four git runs). A call waits for its answer, so reads never overlap,
  but a folder that changes constantly keeps the view busy.
- The whole tree is sent after every event: thousands of changed files make a large tree.
- `[requires] spawn = ["git"]`: git must be on the agent machine's `PATH`.
- About 165 KiB built with the release profile here; `wasm-opt -Oz` takes more off.
