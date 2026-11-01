# 0102 · The CLI installs from releases only; the examples are read in orrery-releases

**Status.** accepted · 2026-11-01 (the user, in session)
**Date.** 2026-11-01
**Amends.** decision [0099](0099-everything-that-runs-is-an-extension.md) §9 (examples are still not
listed or installed, but their source is published) and §11 (where a reader finds them).

## Context

- `kouji-dev/orrery` is private. The docs and the installer still offered
  `cargo install --git https://github.com/kouji-dev/orrery orrery-cli`, which no visitor can run.
- The extension docs link to `harness/extensions/examples/*` in the same private repository, so
  every example link answers 404, and decision 0099 had said examples are never published.

## Decision

1. **The `orrery` CLI is installed from release binaries only.** `install.sh` and `install.ps1`
   download it from `kouji-dev/orrery-releases`; there is no build-from-git route in the docs or
   in an installer's error. A machine with no build says so and where to ask for one.

2. **The examples are published as source in `kouji-dev/orrery-releases`, under `examples/`.**
   Each keeps its folder name (`examples/node-hello`, `examples/acme-client`, …). They stay
   samples: not in `extensions.json`, no release zips, never installed by name. The docs link
   there.

3. **This repository stays their source.** The tests run them (`orrery-cli`, `orrery-harness`,
   `orrery-host-wasm`, `orrery-host-rpc`, the workspace), so they are not deleted here; each
   harness release copies them to `orrery-releases/examples/` (source only: no `node_modules`,
   `target` or build output), so what a reader sees is what was tested.

## Consequences

- `docs-site/start/install.md` loses "Build from source"; `landing/install.sh` loses the
  `cargo install --git` hint.
- The extension docs' example links point to
  `https://github.com/kouji-dev/orrery-releases/tree/main/examples/<name>`.
- The harness release gains a step that syncs the examples (plan 43 W3.1, with the release
  packaging); the first copy is a pull request to `orrery-releases` made by hand.
- Drawbacks:
  - Two copies of each example: an edit here reaches readers only at the next release.
  - Someone on a machine with no release build cannot install Orrery at all until one exists.
- Limits:
  - Examples in `orrery-releases` are read-only mirrors; a pull request against them there is
    not merged, it is redone here.
  - Until the first sync lands, the docs' example links answer 404.
