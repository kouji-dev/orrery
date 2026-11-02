# Manual testing: build Orrery and test it beside the installed one

The installed Orrery lives in `~/.orrery` (config, extensions, trust). A build from this checkout
gets its own home, `ORRERY_HOME` (default `~/.orrery-dev`), so the two never share a file. Every
command is a `pnpm` script at the repo root.

The deep reference (fixtures, ConPTY, extensions, the node, the relay) is
[running-locally.md](running-locally.md); the per-area checklists are the `manual-testing` skill.

## Build

| Command | What it does |
|---|---|
| `pnpm orrery:build` | `orrery` and every shipped extension (debug), installed into the dev home's `extensions/` |
| `pnpm orrery:build --fresh` | the same, after emptying the dev home's `extensions/`: drops an extension removed or renamed in the repo |
| `pnpm orrery:build:release` | the same, release profile (slower, closer to a release) |
| `pnpm orrery:where` | the dev home, the target folder, and whether each binary is built |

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
| `pnpm orrery:dev install anthropic` | install one of Orrery's own from the release |
| `pnpm orrery:dev:release …` | the same, on the release build |
| `orrery` | the installed Orrery, untouched |

## A first run from nothing

```sh
pnpm orrery:reset        # deletes the dev home (never ~/.orrery)
pnpm orrery:dev          # creates config.toml, installs the defaults, opens the TUI
```

The defaults come from the release matching the build's version (`harness-v<version>`). Between
releases, the build's version may be one that was never released: then run `pnpm orrery:build`
again (it installs them from the build instead).

## The ADE on the dev build

In `orrery-ade`, before `pnpm dev`:

```powershell
$env:ORRERY_HOME = "$HOME\.orrery-dev"
$env:ORRERY_HARNESS_BIN = "<target>\debug\orrery.exe"     # pnpm orrery:where prints it
```

## Before you test

- Check which `orrery` your shell runs (`Get-Command orrery -All` / `which -a orrery`). An old
  `cargo install` in `~/.cargo/bin` shadows the installed one and has the providers compiled in.
- No paid model unless you mean it: the fixture (`--provider fixture:<file>`) or Ollama.

## Limits

- `ORRERY_HOME` moves the user layer only. A workspace's own `.orrery/` (its config, sessions and
  local agents) is shared by both builds when you open the same folder.
- Credentials and the managed layer are not moved: provider keys in the environment, the OS
  keychain and the managed `config.toml` reach both builds.
- `pnpm orrery:build` rebuilds everything the shipped set needs; a first build takes minutes.
- `pnpm orrery:reset` and `--fresh` refuse when `ORRERY_HOME` points at `~/.orrery`.
- Close the dev `orrery` before `pnpm orrery:build`: Windows will not replace an extension a running
  session uses (`--fresh` says so and stops; a plain build reports the extension as not copied).
- The staleness warning reads modification times, so it can miss a change you undid by hand, and
  is skipped outside a git checkout.
