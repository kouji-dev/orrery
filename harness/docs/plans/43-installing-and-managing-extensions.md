# Plan 43 · Extensions: listed and searched, installed by language, managed everywhere (decision 0098)

**Goal.** First, a person finds extensions: the list in `orrery-releases` is listed and searched
on the site, in `/extensions`, in the ADE and in the chat, with its tags and dates. Then any
extension installs from one root manifest, by language, from its release; Orrery's own are
published the same way; and the same five acts (browse, install, load/unload, remove, update) work
everywhere. The ADE's page becomes Add-ons.
**Covers.** Decisions [0098](../decisions/0098-install-by-runtime-and-managing-extensions.md), [0100](../decisions/0100-finding-installing-and-updating-from-the-harness.md) and [0099](../decisions/0099-everything-that-runs-is-an-extension.md) (its §4–§10; its §1–§3 and §11 are [plan 44](44-everything-that-runs-is-an-extension.md)); builds on
[0097](../decisions/0097-the-index-lives-in-orrery-releases.md) (`extensions.json`), 0065 §4,
0066/0069 (shipped extensions), 0083 (consent), 0003 (config is the setup).

## What is settled

| Topic | Settled |
|---|---|
| The list | `extensions.json` at the root of `kouji-dev/orrery-releases` `main`, read raw; edited by hand, by pull request (orrery-releases PR #1 adds it, empty) |
| Entry fields | `id`, `name`, `description`, `author`, `source`, `repository`, `version`, `keywords` (tags), `capabilities`, `kinds` (`client`, `provider`, `session-store`, `tools`, `commands`, `ui`, `agents`), optional `npm`, optional `builtin`, optional `added` / `updated` (ISO 8601) |
| Statistics | A separate `extensions-stats.json` beside the list, keyed by id (downloads, last release), written by a bot **later**. Every view works without it |
| The manifest | One `orrery.toml` at the extension's root: shared `[extension]`, `[provides]`, `[requires]`; one `[lang.<name>]` table per language (`runtime`, `command`/`args` or `path`/`entry`/`build`). Old single-`runtime` manifests keep working |
| Choosing a language | `--lang <name>`; else the compiled build for this machine, then `node`, then `python`; install says which it took |
| Install by runtime | compiled: `<id>-<version>-<lang>-<target>.zip` from the release + `checksums.txt`, never built; `node`: a bundle, from the release (`-node-any.zip`) or npm (`npm:`), nothing installed; `python`: pinned requirements; `wasm` / `none`: files. A repo with no release: a **sparse** clone of the root manifest and the folder its `path` names, then the lockfile with scripts off and the `build` step after consent |
| Where the manifest is read | From the release (`<id>-<version>-orrery.toml` asset), so a private source repo needs no token. A repo without releases is cloned. Private repos with a token: later |
| Built-ins | Orrery's own extensions (0099 §1), published as release zips on `harness-vX.Y.Z` in `orrery-releases` and listed `"builtin": true` with their `kinds`; update with Orrery only. What is required and offered at first run is plan 44 |
| Targets | The ones Orrery ships for: `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`, `x86_64-pc-windows-msvc`, `aarch64-apple-darwin` |
| Ink | Published to npm (`@getorrery/client-ink`: library and client in one package) and as `ink-<v>-node-any.zip`; its rasteriser moves to `@resvg/resvg-wasm`, measured against native first |
| The page | Stays "Extensions"; each card shows its `kinds`, and they filter |
| Managing | Browse, install, load/unload, remove (configuration kept unless asked), update: the same in the CLI, `/extensions`, the ADE and the chat. The agent may suggest; the person confirms |
| The ADE | Its page is **Add-ons**: Extensions (the harness's) and IDE add-ons (language servers, grammars) |
| Examples | Not published, not listed: samples to read and copy |
| `/extensions` (0100) | One list of every extension: ● installed, ○ not, ↑ update available, unloaded dimmed; a subtitle (version, kinds, loaded; or kinds, author, description; or "comes with Orrery"); filters All · Installed · Updates (Tab); `/` search. Space selects several; `i` install, `u` update, `x` remove (config kept by default), `l` load/unload, Enter details, Esc backs out |
| Batches (0100) | One consent listing each extension's grants and build step (any one can be unticked); progress per extension (download, verify, consent, dependencies, build, ✓ / ✗ with its fix); a failure does not stop the others; a summary at the end |
| Updates (0100) | At open, after the screen is drawn, a background check from the cached list (at most daily; `[extensions] checkUpdates = "daily" \| "off"`); a notice offers to update them all (`/extensions update`, `U`) or review them; not repeated for the same set; a loaded extension restarts after its update, its placements back; built-ins update with Orrery only; `run -p` / `--json` never check |
| The site's GitHub links | Point to `kouji-dev/orrery-releases` (public): `kouji-dev/orrery` is private and answers 404 to visitors |
| The installer | One trait, implemented once per language (compiled, `node`, `python`, `wasm`, `none`): check the toolchain, resolve, fetch and verify, install dependencies, build, say how it runs, remove |
| Lockfile | Required for a cloned JS or Python extension |
| Consent | After download and verify, before any dependency is installed or command runs; stronger verification later |
| The agent | Searches the list and may call `ext.suggest {id, reason}`: a card with Install / Not now; it never installs; once per extension per session, never after "Not now", a config key turns it off |

## Impact check

| | |
|---|---|
| **Levels** | Extensions (manifest `[lang.*]`, install sources, remove with kept config); UI (`/extensions`, Add-ons, the chat, the site); Release (zips, manifests, `builtin` entries) |
| **Invariants** | Consent is the host's: installing, removing and a build step always ask. Config is the setup: load, unload and remove are config or file changes |
| **Decisions amended** | 0065 §4 (a build step may run after consent), 0097 (`builtin`, `kinds`, `npm`, `added`/`updated`, the stats file; `github:` of a compiled extension means its release) |
| **Breaks** | Nothing: today's sources, manifests and installed extensions keep working |

**UX check.** First seen: the list, searchable, newest or recently updated first. Waiting: a cached
copy shows at once, then refreshes. Failure: list unreachable says so with the URL and a retry; an
install names the step that failed and its fix. Empty: no entries yet says how to list one. 80 and
40 columns and no colour for `/extensions`. Compared with VS Code's extensions view and pi.dev's
packages: we keep configuration on remove and ask grants before anything runs; downloads come later.

## Execution order: design and code (plans 43 and 44)

One order for both plans. Design comes before the code that draws it; each phase ends with its
specs green and its docs written. Wave numbers point at the details below and in
[plan 44](44-everything-that-runs-is-an-extension.md).

### Phase 0 · Now (touches nothing your deployment branch touches)

**Design**
- Landing-03 / 03b / 04 / 04b: `kinds` on cards and as a filter, tags, `added` / `updated` and
  sorting by them, both install commands (release and npm), the "Comes with Orrery" badge
  (43 W0.3).
- H2-Sessions-40 (`/extensions`), redrawn to decision 0100: one list with the ● ○ ↑ markers and
  subtitles, the filters and search, the selection, the batch consent, per-extension progress and
  the summary, and which required roles are filled; 80/40/no colour (43 W0.3, W3.4; 44 W0.2).
- The update notice at open (from H2-Feedback-32-update's look): how many, update all, review,
  dismissed; and the ADE's equivalent (ADE-12-updates) (43 W3.7).
- App-05 (the ADE's Add-ons): kinds, the built-in badge, both install commands, the roles
  (43 W0.3).
- New boards: the new-install question in plain text (yes; no with the commands; the provider
  pick; offline) at 80/40/no colour, and the refusal of `run -p` with a role missing; the ADE's
  first-run dialog (44 W0.2).

**Code**
- The list's schema (`kinds`, `npm`, `added`, `updated`, `builtin`):
  `orrery-registry/src/list.rs` and its tests; orrery-releases PR #1's check and readme, before it
  merges (43 W1.1).
- The site: `landing/extensions/extensions.mjs` and both pages (kind filter, sort, dates, both
  commands, `extensions-stats.json` read when present); `scripts/site/extensions.test.mjs`
  (43 W1.2).
- `orrery ext browse`: `orrery-cli/src/cmd/ext.rs`, `args.rs`, its tests,
  `docs-site/reference/cli.md` (43 W1.3).
- `/extensions` as one list, read-only for now (markers, subtitles, filters, search):
  `clients/cells/src/el/extensions.rs` and ratatui, Ink in the same change (decision 0096)
  (43 W1.4).
- The site's GitHub links point to `https://github.com/kouji-dev/orrery-releases`: `landing/index.html`,
  `ade.html`, `compare.html`, both extensions pages, and the docs pages' header from
  `scripts/site/build-docs.mjs` (20 links today) (43 W1.5).
- Fixes carried over: the timer race at extension load (hold early `timer/set` like early
  `ui/*`, `orrery-ext-api/src/facades.rs`); the ADE's start bundle over budget (load
  `@getorrery/bind` lazily, in `orrery-ade`).

**Gate:** merge orrery-releases PR #1; the page goes live (empty list).

### Phase 1 · The layout (after the deployment branch merges)

**Code:** 44 W1: `git mv` into `core` / `sdk` / `extensions` / `examples`; ratatui and Ink each
split into library and client; every path (root `Cargo.toml`, `pnpm-workspace.yaml`,
`scripts/release/*`, `harness/xtask`, `.github/workflows/*`, `include_str!` in
`orrery-host-rpc/src/sdk.rs`, test fixture paths, docs, `CLAUDE.md`). One commit of its own.

### Phase 2 · Install by language

**Code**
- The manifest's `[lang.<name>]`: `orrery-ext-api/src/manifest.rs`; `orrery ext test` per
  language (43 W2.1).
- The installer trait and its implementations, one per language: `orrery-registry`
  (`install.rs`, `source.rs`, `fetch.rs`, `artifact.rs`, new `lang/`); release resolution
  and `checksums.txt`; the sparse clone; the required lockfile; consent after verify in
  `orrery-cli/src/cmd/install.rs` (43 W2.0, W2.2, W2.3).
- The author template workflow (build matrix, zips, manifest asset, checksums) and its page in
  `docs-site/extend/publish.md` (43 W2.4).
- Ink: `@resvg/resvg-wasm` in `clients/anim-ts/src/raster.ts`, timed on the animation fixtures
  first; `clients/ink`'s package becomes library and client (43 W2.5).
- The SDK additions: `SDK_CRATES` / `PACKAGES` in `scripts/release/bump-harness.mjs`,
  `publish-crates.mjs`, `publish-npm.mjs`; `@getorrery/conformance` (44 W2).

### Phase 3 · Publishing ours, the session store, required roles

**Code**
- Release packaging: new `scripts/release/package-extensions.mjs`; `harness-release.yml` zips
  each extension per target in the build matrix, Ink once, uploads them with their manifests and
  `checksums.txt`, publishes Ink to npm, writes the `builtin` entries into `extensions.json`
  (43 W3.1). **Only after Phase 2's install by zip ships.**
- The session store as an extension, measured first: `orrery-ext-session-sqlite`,
  `orrery-session`, `orrery-harness/src/build.rs` and `resume.rs` (44 W3).
- Required roles: the start check per kind in `orrery-cli` (bare `orrery`, `run -p`,
  `--json`); the plain-text new-install question in `orrery-cli/src/flows/setup.rs` with the
  default ids; `landing/install.sh` and `install.ps1` copy only the binaries; archives stop
  staging extensions (44 W4).

### Phase 4 · Managing everywhere

**Design:** ADE-18 / Phone-05 gain the `ext.suggest` card (reason, grants, Install / Not now) (43 W3.6).

**Code**
- The five acts in the CLI, several ids at once, `browse --updates`, `update --all`:
  `orrery-cli/src/cmd/ext.rs`; configuration kept on remove in `orrery-config` (43 W3.3).
- The TUI's `/extensions` to decision 0100 (selection, `i` / `u` / `x` / `l`, batch consent,
  progress, summary): cells, ratatui, and Ink in the same change (43 W3.4).
- Updates: the background check at open, `[extensions] checkUpdates`, the notice,
  `/extensions update` and `U`, restarting a loaded extension after its update
  (`orrery-cli`, `orrery-harness`, cells and Ink) (43 W3.7).
- The acts as client requests on the wire (`orrery-proto`, `orrery-cli/src/control.rs`); the chat
  in `clients/chat-angular`; the ADE's Add-ons in `orrery-ade`, a paired pull request (43 W3.5).
- The agent's list search and `ext.suggest`, searchable: `orrery-tools/src/core_tools.rs`
  (43 W3.6).
- The chat follows (decision 0101): `clients/chat-angular` draws every extension and tool state
  of this phase from the same fixtures as ratatui and Ink; the ADE's Add-ons split into IDE
  add-ons and Extensions, Extensions through the harness only (43 W3.8).

### Phase 5 · Docs and proof

docs-site pages, each with Limits (43 W4.1, 44 W5.1); proofs in both modes: ConPTY scripts in
`orrery-cli/tests/conpty/` at 80 and 40, `run -p` and `--json`, `serve` + `attach` (43 W4.2,
44 W5.2).

### Outside this repository

Your next harness release publishes the `@getorrery/*` packages; then ADE PR #2 merges, with its
range bumped to that version.

## Waves

### Wave 0 · Paper and design
- [x] **W0.1 Decisions** 0098 (with §1 one manifest and §5 listing first folded in) and 0099; `vision.md` rows; 0065, 0097 and 0098 status lines.
- [x] **W0.2 Mockups**, not built: `H2-Sessions-40-extensions-manage` (TUI `/extensions`),
  `App-05-Extensions` as Add-ons, `ADE-18-chat-extensions`, `Phone-05-chat-extensions`.
- [x] **W0.3 Mockup follow-ups**: the site and `/extensions` boards show `kinds` on cards and as a
  filter, tags, `added` / `updated` and sorting by them, both install commands (release and
  npm), and the "Comes with Orrery" badge (Landing-03/04, H2-Sessions-40, App-05).

### Wave 1 · Listed and searched (now)
- [x] **W1.1 The list's schema** gains `kinds` (a fixed set) and optional `npm`, `added`,
  `updated`, `builtin`; the orrery-releases CI check and readme say so, **in PR #1 before it
  merges**; `orrery-registry`'s list parser accepts them.
- [x] **W1.2 The site** (`/extensions/`): search by name, description, author and tags; filter by
  kind and by tag; sort by added / updated / name; both install commands; show the dates; read `extensions-stats.json` when present
  (downloads, last release) and show nothing when absent.
- [x] **W1.3 The CLI**: `orrery ext browse [query] [--kind k] [--tag t] [--sort added|updated|name] [--json]`
  over the same list (cached, offline from the last copy).
- [x] **W1.4 `/extensions` as one list** in the TUI (decision 0100 §1): installed and not, the
  ● ○ ↑ markers and subtitles, filters, search; read-only for now (acting on it arrives in
  Wave 3).
- [x] **W1.5 The site's GitHub links** go to `kouji-dev/orrery-releases` (every page, and the
  docs pages' header in `build-docs.mjs`).

### Wave 2 · One manifest, install by language
- [ ] **W2.0** The installer trait (decision 0099 §4) and its first implementations, the **Moved to [plan 46](46-separate-releases-and-defaults.md) (decision 0104).**
  existing sources (`npm:`, `crate:`, git, path) moved behind it unchanged.
- [ ] **W2.1** `[lang.<name>]` in the manifest (`orrery-ext-api`), additive; `--lang`; the choice **Moved to [plan 46](46-separate-releases-and-defaults.md) (decision 0104).**
  order; `orrery ext test` per language.
- [ ] **W2.2** Compiled: read `<id>-<version>-orrery.toml` from the release, download the **Moved to [plan 46](46-separate-releases-and-defaults.md) (decision 0104).**
  `<lang>-<target>` zip, verify `checksums.txt`, unpack; refusals name the targets that exist.
- [ ] **W2.3** Node: a bundled `-node-any.zip` or an `npm:` package, nothing installed. Python: **Moved to [plan 46](46-separate-releases-and-defaults.md) (decision 0104).**
  pinned requirements. A repo with no release: sparse clone (manifest + the declared `path`),
  a lockfile required, installed with scripts off, the `build` step after consent.
- [ ] **W2.5 Ink**: `@resvg/resvg-wasm` in `anim-ts`'s rasteriser, timed against native on the
  animation fixtures (fallback: each platform's native build in the package); the npm package
  becomes library and client (`orrery.toml` + bundle at its root).
- [ ] **W2.4** A template workflow for authors (build matrix, zips, manifest asset, checksums). **Moved to [plan 46](46-separate-releases-and-defaults.md) (decision 0104).**

### Wave 3 · Built-ins published, managed everywhere
- [ ] **W3.1** The harness release (one script, `scripts/release/package-extensions.mjs`) zips **Moved to [plan 46](46-separate-releases-and-defaults.md) (decision 0104).**
  each Rust extension per target in the build matrix and Ink once (`-node-any`), uploads them with
  each manifest and one `checksums.txt` to `harness-vX.Y.Z`, publishes Ink to npm, and writes the
  `builtin` entries (with `kinds`) into `extensions.json` on `orrery-releases` `main`. **Only after
  W2.2 ships**: an entry the CLI cannot install must never be listed. A dry run zips without
  uploading.
- [ ] **W3.2** Install refuses a built-in at another version than the running Orrery.
- [ ] **W3.3** CLI `orrery ext install|load|unload|remove [--config]|update`, several ids at once,
  `browse --updates`, `update --all`, each with `--json`; remove keeps `[extensions.<id>]` unless
  `--config`; reinstall picks it back up.
  - [x] `orrery remove <id> --purge-config` (the flag's name, 2026-12-08): the table is kept without it and
    deleted from the user `config.toml` with it; one of Orrery's own keeps it (it holds `enabled = false`).
- [~] **W3.4** TUI `/extensions` (decision 0100 §2–§4; rows, search box and arrows by decision 0107, building 2026-11-02): Space selects, `i` / `u` / `x` / `l`,
  Enter details; one consent for a batch listing each extension's asks, untick any; progress per
  extension and a summary; the list stays usable while a batch runs. Ink in the same change.
- [ ] **W3.5** The same acts as client requests on the wire; the ADE's **Add-ons** (rename with
  aliases; paired pull request) and the chat (browse, install, the agent's suggestion through
  consent).
- [ ] **W3.1b The examples in `orrery-releases`** (decision 0102): the harness release copies
  `harness/extensions/examples/*` (source only, no `node_modules`, `target` or build output) to
  `orrery-releases/examples/`; the first copy is a pull request made by hand. Only after the
  deployment branch merges.
- [ ] **W3.6** The agent's tools, searchable (decision 0082): a list search and `ext.suggest`,
  with the card, the once-per-session rule and the config key to turn suggestions off.
- [ ] **W3.7 Updates** (decision 0100 §5): after the screen is drawn, a background check from the
  cached list, at most daily (`[extensions] checkUpdates`); the notice (how many, update all,
  review; not repeated for the same set); `/extensions update` and `U`; a loaded extension
  restarts after its update with its placements restored; built-ins excluded; never in
  `run -p` / `--json`. The key in `docs-site/reference/config-keys.md`.
- [~] **W3.8 The ADE and the chat follow** (decision 0101): the ADE's Add-ons in two parts,
  IDE add-ons (its own LSP, grammars, code servers) and Extensions (the harness's, every act a
  client request to the attached harness, no installer of its own, a clear state when none is
  attached); `clients/chat-angular` gains the `/extensions` list and acts, batch consent,
  progress, the update notice, the `ext.suggest` card, the required-roles question and the tool
  states, matched state by state against the conformance fixtures; Cloud web and the ADE bump
  `@getorrery/chat`. **One agent owns this in every wave that changes what the harness shows about
  extensions or tools** (the chat agent: `clients/chat-angular`, plus the ADE's paired pull
  request), so the chat never ships behind ratatui and Ink.
  - [x] The desktop app's Add-ons (2026-12-08, board Add-ons 01-08 and 11): the cursor bar, Space and the
    batch bar, one consent per batch with untick, progress per extension (one at a time) with a summary and
    Retry, the details with both install commands, the remove that keeps the configuration unless ticked, the
    keys of 01, and the list's states (refreshing, no list, a copy kept, only built-ins). `ext browse --json`
    gains `npm` and `capabilities` from the list entry.
  - [ ] Not built: sizes, hashes, dependency and build lines on the progress steps (the CLI reports download,
    verify and install only); the update-only grant diff; the keyboard focus states (board 09).
  - Dropped: the IDE add-ons part, by decision 0144 (no separate IDE add-ons).

### Later (not in this plan)
- The statistics bot writing `extensions-stats.json` (daily snapshots of release and npm
  downloads, last release).
- Private repositories with a token.
- Keyword discovery of unlisted packages (an "unreviewed" section), if ever.

### Wave 4 · Docs and proof
- [ ] **W4.1** docs-site: finding extensions, the manifest's `[lang.*]`, publishing a compiled
  extension (the zip format), managing extensions, Add-ons; each with Limits.
- [ ] **W4.2** Proof in both modes: ConPTY (`/extensions` at 80 and 40: search, select two,
  install with progress, the update notice and update all), `orrery ext … --json`,
  `serve` + `attach`.

## Open questions

- None left. Renaming the board file `App-05-Extensions` to Add-ons happens with the layout move
  (plan 44).

## Risks

- A JS build step runs code at install, after consent; its dependencies are the author's.
- About 75 release zips per harness release (18 Rust extensions × 4 targets, plus Ink).
- `resvg-wasm` may be too slow for animations; measured before Ink switches.
- orrery-releases PR #1 must not merge with the old schema check, or the first entry with `kinds`
  fails it.
- The ADE rename touches settings and docs people use: aliases.
- Built-ins stay locked to Orrery's version until the extension protocol's compatibility is
  guaranteed.
- Search over `extensions.json` is client-side: fine for hundreds of entries, to revisit at
  thousands.

## Done when

- The list is searchable by tags and dates on the site, in `orrery ext browse` and in
  `/extensions`, with and without `extensions-stats.json`.
- `orrery install github:<a compiled extension>` installs on Windows, macOS and Linux from its
  release, picking the language; a Node one with its build step.
- `orrery install git` restores a built-in from `orrery-releases`.
- Browse → install → unload → remove (keeping config) → reinstall works in the CLI, the TUI, the
  ADE and the chat, proven in both modes.
- In `/extensions`, two extensions selected with Space install in one batch with their progress;
  at open, the harness says which can be updated and updates them all on request.
- The site's GitHub links open `kouji-dev/orrery-releases`.

## State

2026-11-01: decisions 0098, 0099 and 0100 written and settled; mockups drawn (follow-ups W0.3 open).
Wave 1 (listing and search) is next. Nothing built.
