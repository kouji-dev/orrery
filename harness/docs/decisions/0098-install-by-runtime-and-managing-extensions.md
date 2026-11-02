# 0098 · One manifest per extension, install by language, built-ins published, managing extensions everywhere

**Status.** accepted · 2026-11-01 (the user, in session). §1 and §5 were settled later the same day,
before anything was built or committed, and are folded in here rather than in a second decision.
Amended by [0099](0099-everything-that-runs-is-an-extension.md): §1 (a Node extension installs from a bundle, by release zip or npm; a clone is sparse) and §2 (required roles are checked and offered, not preinstalled). §3 given its shape in `/extensions` by [0100](0100-finding-installing-and-updating-from-the-harness.md). §4 made precise by [0101](0101-the-ade-and-the-chat-manage-extensions-as-the-harness-does.md) (IDE add-ons and Extensions never mix; the ADE manages extensions only through the harness). §1 and §2 amended by
[0104](0104-one-extension-zip-discovery-and-install-from-a-repo.md): the zip's name and checksum file, `crate:` dropped, built-ins as separate zips.
**Date.** 2026-11-01
**Amends.** decision [0065](0065-extensions-listed-and-verified.md) §4 ("install runs no code":
a declared build step may run, after consent); decision
[0097](0097-the-index-lives-in-orrery-releases.md) (list entries gain `builtin`; a `github:`
source of a compiled extension means its release, not its code). Builds on decisions
[0066](0066-every-extension-is-a-process.md)/[0069](0069-extensions-live-in-dot-orrery.md)
(shipped extensions) and [0083](0083-asking-and-telling-the-person.md) (consent is the host's).

## Context

- `orrery install` fetches and unpacks; it never builds and never runs install scripts. So a
  compiled `process` extension (all 20 in `harness/extensions/crates`) can only arrive inside the
  harness archive: no source carries a ready binary for each platform.
- A JS extension cloned from git has no dependencies until something installs them.
- The ADE calls its LSP servers and grammar packs "extensions", which collides with the
  harness's extensions; a person managing both sees two different things under one word.
- `/extensions` in the TUI shows what is loaded and its processes, but cannot browse the list,
  install, remove or keep a removed extension's configuration.

## Decision

1. **One `orrery.toml` per extension, at its root, with one table per language.** What is
   shared sits at the top (`[extension]` id, version, name; `[provides]`; `[requires]`): one
   extension, one version, the same grants in every language. Each language has its own
   `[lang.<name>]` table (`[lang.rust]`, `[lang.node]`, …) with its `runtime` and how it runs
   (`command` + `args`, or `path` + `entry` + `build`). Install reads that one file; it never
   scans folders. `--lang <name>` picks a table; without it, install takes the compiled build if a
   zip exists for this machine, then `node` if Node is installed, then `python`, and says which it
   took. A manifest with a single top-level `runtime` and no `[lang.*]` keeps working as today
   (additive). Each language's `runtime` decides how it installs:

   | Runtime | Install |
   |---|---|
   | `process` (Rust, Go…) | Download `<id>-<version>-<lang>-<target>.zip` from the source's GitHub **release** (`orrery.toml` + the program at the zip's root), verify it against the release's `checksums.txt`, unpack. Never builds. No zip for this machine: refused, naming the targets that exist. |
   | `node` | Clone; install exactly the lockfile with scripts off (`npm ci --ignore-scripts`, or `pnpm install --frozen-lockfile --ignore-scripts`, chosen by the lockfile present); then the declared build step `[install] build = "…"`, shown in the consent prompt and run only after "yes". |
   | `python` | Clone; install the pinned requirements. |
   | `wasm`, `none` | Files only. |

   `npm:` and `crate:` sources stay, unchanged. A version `X.Y.Z` is the release tag `vX.Y.Z`
   unless the source names a tag (`#tag`); no version is the latest release. Non-compiled
   languages may also ship a single `<id>-<version>-<lang>-any.zip` (files + lockfile), installed
   without a clone.

   **The manifest is read from the release, not the repository.** A release carries the
   extension's root `orrery.toml` as an asset (`<id>-<version>-orrery.toml`) beside its zips and
   `checksums.txt`, so a private source repository needs no token: Orrery's own extensions publish
   to the public `orrery-releases`. A repository without releases is cloned and its root
   `orrery.toml` read. Private repositories with a token (the person's git credentials,
   `GITHUB_TOKEN` or `gh` auth; never stored by Orrery) come later.

2. **Built-in extensions are published like any other.** Each harness release uploads every
   built-in as `<id>-<version>-<lang>-<target>.zip` with its `orrery.toml` (+ `checksums.txt`) on its own `harness-vX.Y.Z`
   release in `orrery-releases`, and writes their entries into `extensions.json` with
   `"builtin": true`. They still ship inside the Orrery archive (first launch needs no
   download). `orrery install <built-in>` restores or reinstalls one. **They update with Orrery:**
   install refuses a built-in whose version differs from the running Orrery's, until the
   extension protocol (`api = "orrery-ext/1"`) is guaranteed compatible across versions.

3. **Managing extensions is one workflow, in every place.** The same five acts, with the same
   names, in the CLI (`orrery ext …`), the TUI (`/extensions`), the ADE and the chat:
   - **Browse** the list (`extensions.json` plus any configured index), with what is installed.
   - **Install** (downloads, asks for the grants, records it).
   - **Load / unload**: start or stop it for this session and those after (its files and
     configuration stay).
   - **Remove**: delete its files; its configuration (`[extensions.<id>]` in `config.toml`)
     **is kept unless the person asks to remove it too**. Installing it again picks the kept
     configuration back up.
   - **Update** (a newer version from the same source; built-ins only with Orrery).

   Every one of them is a config change or a file change a person can also make by hand
   ([decision 0003](0003-config-is-the-setup.md)). Installing and removing are always the person's acts: the agent may
   suggest one, and the host asks; nothing is installed without that answer.

4. **The ADE says "Add-ons".** Its page becomes **Add-ons**, with two kinds:
   - **Extensions**: the harness's, the same five acts as above, through the harness.
   - **IDE add-ons**: the ADE's own packs (language servers, grammars…), as today.

   The agent chat, in the ADE and wherever `@getorrery/chat` runs, offers the same browse and
   install, through the same consent.

5. **Listing and search come first; statistics later, in their own file.** The extensions page
   and every browse view list `extensions.json` and search it by name, description, author and
   tags (`keywords`), and sort by when an entry was added or last updated. An entry may carry
   `added` and `updated` dates (ISO 8601). Statistics (downloads, last release) go in a second
   file, `extensions-stats.json` beside the list, keyed by id and written by a bot later; until it
   exists every view works without it and shows no numbers. The list stays edited by hand, by
   pull request.

## Consequences

- `orrery-registry`/`orrery-cli`: release-zip download per target with checksums, the `node`
  and `python` install recipes, `[install] build` in the manifest, kept configuration on remove,
  `builtin` in list entries.
- The harness release workflow zips each built-in per target and updates `extensions.json`.
- The TUI's `/extensions`, the ADE's Add-ons page and the chat each get browse and install; the
  mockups first.
- A template workflow (build matrix, zip, `checksums.txt`) for authors of compiled extensions.
- Drawbacks:
  - A JS install now runs code (the build step), after consent; its dependencies are only as
    trusted as the lockfile, which nobody here reviews.
  - About one zip per built-in per target on every release (≈100).
  - Node, npm or pnpm, or Python must be on the machine for those runtimes.
  - Built-ins cannot update ahead of Orrery yet.

## Open questions

- Which built-ins stay in the archive and which install on demand (providers, `lsp`, `graders`);
  whether `fixture` stops shipping to users.
- The exact target list for release zips.
- Whether a JS or Python extension without a lockfile is refused or installed with a warning.
