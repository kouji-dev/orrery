# Manual testing: build Orrery and test it beside the installed one

The installed Orrery lives in `~/.orrery` (config, extensions, trust). A build from this checkout
gets its own home, `ORRERY_HOME` (default `~/.orrery-dev`), so the two never share a file. Every
command is a `pnpm` script at the repo root.

The deep reference (fixtures, ConPTY, extensions, the node, the relay) is
[running-locally.md](running-locally.md); the per-area checklists are the `manual-testing` skill.

## How the dev home gets its extensions

The same way a user's does: by installing them. The build only builds; nothing is copied.

1. `pnpm orrery:build` builds `orrery` and stages every shipped extension, ready to run, in
   `<target>/debug/extensions/<id>/`.
2. `pnpm orrery:dev` adds one key to the dev home's `config.toml` when it is missing
   ([decision 0106](decisions/0106-extension-sources-and-validated-local-installs.md)):
   ```toml
   [registry]
   extensionSources = ["<target>/debug/extensions"]
   ```
3. Orrery then takes its own extensions from that folder instead of the release on GitHub: the
   first run installs the defaults (`ratatui`, `openai-compat`, `builtin`), `orrery install git`
   installs one more, `/extensions` and `orrery ext browse` list what the folder has.

## Build

| Command | What it does |
|---|---|
| `pnpm orrery:build` | `orrery` and every shipped extension (debug), staged in `<target>/debug/extensions` |
| `pnpm orrery:build:release` | the same, release profile (slower, closer to a release) |
| `pnpm orrery:where` | the dev home, the target folder, and whether each binary is built |
| `pnpm ade:try` | the ADE by hand: builds what is missing, copies `orrery`, `orrery-app` and the shipped extensions aside, links the launcher, the Changes (JSX and Rust), Files and Performance views into the dev home, and opens `orrery --ade` in this checkout (`-Scratch`: a throwaway git folder with one change; `-Workspace <folder>`: any folder). `-Build` rebuilds, `-Window` opens the window, `-Clean` stops the dev node and removes the copies |
| `pnpm desktop:dev` | the desktop client (plan 58): builds `orrery-desktop`, runs a copy of it with `--dev <this checkout>` on the dev home and its node, and its window ("Orrery (dev)") loads the shell again when a file under `harness/clients/desktop/ui` or `harness/clients/app/ui` is saved |

`pnpm ade:try` limits: PowerShell 7 (`pwsh`); the Rust views (Changes in Rust, Performance) need `rustup target add wasm32-wasip2`; it honours
`NO_COLOR`, so a shell that sets it shows no colours; it builds where `CARGO_TARGET_DIR` points, else into the
repository's `target/`.

`pnpm desktop:dev` limits: it needs `pnpm ade:try -Build` once before (the dev node runs from that copy of `orrery`,
with the views it links; without it the command says so); reload on Windows only (macOS opens the checkout's shell
and never reloads); the sources are looked at twice a second; a reload starts the shell again, so an open dialog
or a picked view is gone, while agents keep running in the node; a file that does not compile keeps the last good
shell and the terminal says why; a Rust change needs the command again, after closing the window.

To reach a state of that window with no key and no click (a check must never take the keyboard), write lines to
`<temp>/orrery-desktop-dev/do.txt`; the window reads the file within a second and deletes it: `mode ide|agent` (shown, never saved),
`rail agents|off|<view key>`, `side on|off`, `below on|off`, `tab <n>`, `screen <name>|none`, `open <view key>`,
`agent <launcher id>` (starts that agent in the workspace, as New agent's Start does: a real CLI, so stop it after),
`agent-in <launcher id> <folder>` (the same in another folder),
`quick-shell` (the rail caret's "Shell in ~": a saved session, so remove it after), `open-session <name>`,
`close-session <name>` (stops it and removes it),
`queue on|off` (the Needs-you list), `theme dark|light|system`, `open-file <path>` (as a view's `run("open-file")`: the Files
extension opens it; a refusal is said in the status bar), or any of the shell's commands (`new-agent`, `extensions`, `machines`, `settings`, `goto`,
`commands`, `keys`). Only with `--dev`.

The desktop's flows have tests that need no window and no key: `cargo test -p orrery-desktop --test <file>` mounts
the shell on nsh's headless engine over a fake node (`harness/clients/desktop/tests/common`) and presses and types
through it: `chrome`, `menus`, `new_agent`, `goto`, `keys`, `terminals`, `screens`, `shell`, plus `update` (the
updater's pure parts). Run one file at a time, as for every suite here.

A node record left by a node that is gone (the computer restarted) no longer leaves the window without a node: the
app starts one and connects to it. With `--dev` the views get the components (`@getorrery/app/ui`) from the checkout
too, compiled as each view loads: a component changed there shows in a view at its next load (its Reload button).
Without `--dev` a view gets the components built into the app: a view that uses a newer one does not load. A state the shell throws on (a bug in a `.tsx` while it is being edited) shows
as an empty window, with nothing in the terminal: save a working file and it draws again.

To check the desktop app's Windows installer beside an installed Orrery, without touching it:
`node scripts/release/desktop-package.mjs --profile debug --no-build --out <folder>` builds the setup from the
last debug build, then `Orrery_<version>_x64-setup.exe /S /FILESONLY /D=<a new folder>` writes the files and the
uninstaller there and nothing else (no old package removed, no registry key, no shortcut, the app not started);
`<that folder>\uninstall.exe /S` takes them away again. A full install (no `/FILESONLY`) removes a per-user install
of the old ADE and takes its Start-menu entry: only on a machine where that is wanted. Checked 2026-12-03 in
files-only mode: the two binaries ran from the folder, and the installed Orrery's registry keys, shortcut and
folder were the same before and after.

A build is never stale: cargo recompiles whatever changed since the last one. `pnpm orrery:dev` warns
when the binary is older than your latest change to a `.rs`, `Cargo.toml`, `Cargo.lock` or
`orrery.toml` (committed or not), naming the command to rebuild.

Cargo runs with `-j 6` into `CARGO_TARGET_DIR`, else the repo's shared cache when the machine has
`~/.claude/scripts/cargo-shared-target.mjs`, else `./target`.

## Run

| Command | What it does |
|---|---|
| `pnpm orrery:dev` | the TUI, as a person meets it |
| `pnpm orrery:dev run -p "hi" --provider fixture:harness/clients/conformance/streams/text-turn.jsonl` | one turn, no TUI, no model |
| `pnpm orrery:dev ext list` | what the dev home has installed |
| `pnpm orrery:dev install anthropic` | one of Orrery's own, from the build |
| `pnpm orrery:dev:release …` | the same, on the release build (its `extensionSources` is the release folder) |
| `orrery` | the installed Orrery, untouched |

## A first run from nothing

```sh
pnpm orrery:reset        # deletes the dev home (never ~/.orrery)
pnpm orrery:dev          # writes extensionSources, then the first run: config.toml, the defaults, the TUI
```

## Installing a local extension

`orrery install <path>` checks a local extension the way a release install does, and refuses with
the fix:

| Path | Example | Checked |
|---|---|---|
| an extension folder | `pnpm orrery:dev install C:\work\my-ext` | the manifest, its `api`, the program `[process]` names, the language |
| a release zip | `pnpm orrery:dev install C:\dist\git-0.2.2-x86_64-pc-windows-msvc-rust.zip` | the same, the name against the manifest, the hash against a `SHA256SUMS` beside it |
| a folder of extensions | `pnpm orrery:dev install C:\…\target\debug\extensions#git` | `#id` picks one |

`--link` uses a folder in place instead of copying it.

## The old ADE on the dev build

The ADE built here is `orrery --ade`: `pnpm ade:try` (see Build). This section is for the old ADE (`orrery-ade`,
frozen). In `orrery-ade`, before `pnpm dev`:

```powershell
$env:ORRERY_HOME = "$HOME\.orrery-dev"
$env:ORRERY_HARNESS_BIN = "<target>\debug\orrery.exe"     # pnpm orrery:where prints it
```

Run `pnpm orrery:dev` once first, so the dev home has its `extensionSources`.

### The old ADE on this checkout's packages

The ADE draws with `@getorrery/chat`, `@getorrery/ui` and the rest. To run it on this checkout's
copies rather than the published ones, link them, from here:

```bash
pnpm ade:link ../orrery-ade                 # build and pack all 9, link them, pnpm install there
pnpm ade:link ../orrery-ade --only chat     # after a change: repack only these
pnpm ade:link ../orrery-ade --undo          # back to the published versions
```

Each package is built and packed as a release would ship it, into the ADE's
`.orrery-dev/packages/`, and the ADE's `pnpm-workspace.yaml` gets an `# ade:link` `overrides` block
pointing at the packs. Each pack is named after its content (`getorrery-chat-0.3.6-<8 hex>.tgz`), so a
rebuilt one is a new path and pnpm installs it. Restart `pnpm dev` after a relink: a running dev server
keeps the copy it bundled.

## The terminal corpus

Recorded sessions of real programs (shells, a pager, vim, a flood, every colour form, wide and combining
characters, modes and OSC) that the node's screen and the window's colour rewrite are checked against
(decision 0166). Each is `harness/core/crates/orrery-node/tests/corpus/fixtures/<name>.bin` (the output, byte for
byte) and `<name>.json` (size, resizes at their byte offsets, tool versions, date).

- **Record:** add a session to `tests/corpus/sessions.json` (`program`, `args`, `cols`/`rows`, `files` written
  into the folder, `history` the shell may see, `steps` of `wait` ms, `type` key by key, `send` raw, `resize`
  `[cols, rows]`), then `cargo run -p orrery-node --example corpus_record -- <name>` (no name: all of them). The
  program runs hidden in a pseudo-terminal (ConPTY on Windows), in a fresh `<temp>/orrery-corpus-<name>/demo`.
- **Check:** `cargo test -p orrery-node --test corpus` (pure: bytes in, screens compared, no terminal);
  `node --test harness/clients/app/ui/sgr.corpus.test.ts` for the colour rewrite. A failure names the fixture,
  the seed (`CORPUS_SEED` replays it), the byte offset and the first differing cell.
- **A gap of the emulator** goes in `tests/corpus/gaps.rs` with its reason; `-- --ignored` runs those and fails
  when one starts to pass.

Rules for a recording:

- **Never the person's history or profile:** shells start with no profile (`-NoProfile`, `--norc`, `cmd /d`),
  `APPDATA` and `HOME` point into the temp folder, and PSReadLine gets `-HistorySavePath` on a temp file holding
  only the session's `history` line.
- **No names:** the prompt is `PS demo> `, `demo$ ` or `demo>`; nothing prints a path (`dir /b`, `ls` without
  `-l`); the recorder replaces the user and machine names with `x`s of the same length, and the `no_personal_names`
  test fails on a fixture that still carries them.
- **No paid call:** an agent CLI only at its start screen, nothing sent.
- **Small:** a fixture over 200 KB is refused; shorten the session.

## Before you test

- Check which `orrery` your shell runs (`Get-Command orrery -All` / `which -a orrery`). An old
  `cargo install` in `~/.cargo/bin` shadows the installed one and has the providers compiled in.
- No paid model unless you mean it: the fixture (`--provider fixture:<file>`) or Ollama.

## Limits

- **`ade:link` edits the ADE's `pnpm-workspace.yaml` and `pnpm-lock.yaml`:** never commit them; `--undo`
  restores both. It refuses an ADE that already has its own `overrides`. Packs, not symlinks: a symlink
  would load this checkout's `node_modules`, and a second Angular with it. A full link builds
  `@getorrery/bind`'s WebAssembly, about a minute.
- `ORRERY_HOME` moves the user layer only. A workspace's own `.orrery/` (its config, sessions and
  local agents) is shared by both builds when you open the same folder.
- Credentials and the managed layer are not moved: provider keys in the environment, the OS
  keychain and the managed `config.toml` reach both builds.
- After a rebuild the dev home keeps its installed copies until you update or reinstall them, as a
  user's do between releases (`/extensions` shows them as updates).
- An install from a folder is not hash-checked (a folder has no `SHA256SUMS`); a zip is, when
  `SHA256SUMS` sits beside it.
- `pnpm orrery:dev` writes `extensionSources` only when the key is missing: switching between
  `orrery:dev` and `orrery:dev:release` keeps the first one's folder until you change it.
- Close the dev `orrery` before reinstalling an extension it is running: Windows will not replace a
  program in use.
- The corpus is recorded on Windows through ConPTY, which rewrites what a program prints: it checks what a
  Windows node sees, not what a program sends on Linux or over SSH. Timing is real, so a session recorded again
  differs byte for byte. The checks compare the visible screen, not the scrollback.
- `pnpm orrery:reset` refuses when `ORRERY_HOME` points at `~/.orrery`.
- The staleness warning reads modification times, so it can miss a change you undid by hand, and
  is skipped outside a git checkout.
