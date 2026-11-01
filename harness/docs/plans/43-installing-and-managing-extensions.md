# Plan 43 · Extensions: listed and searched, installed by language, managed everywhere (decision 0098)

**Goal.** First, a person finds extensions: the list in `orrery-releases` is listed and searched
on the site, in `/extensions`, in the ADE and in the chat, with its tags and dates. Then any
extension installs from one root manifest, by language, from its release; Orrery's own are
published the same way; and the same five acts (browse, install, load/unload, remove, update) work
everywhere. The ADE's page becomes Add-ons.
**Covers.** Decision [0098](../decisions/0098-install-by-runtime-and-managing-extensions.md); builds on
[0097](../decisions/0097-the-index-lives-in-orrery-releases.md) (`extensions.json`), 0065 §4,
0066/0069 (shipped extensions), 0083 (consent), 0003 (config is the setup).

## What is settled

| Topic | Settled |
|---|---|
| The list | `extensions.json` at the root of `kouji-dev/orrery-releases` `main`, read raw; edited by hand, by pull request (orrery-releases PR #1 adds it, empty) |
| Entry fields | `id`, `name`, `description`, `author`, `source`, `repository`, `version`, `keywords` (tags), `capabilities`, optional `builtin`, optional `added` / `updated` (ISO 8601) |
| Statistics | A separate `extensions-stats.json` beside the list, keyed by id (downloads, last release), written by a bot **later**. Every view works without it |
| The manifest | One `orrery.toml` at the extension's root: shared `[extension]`, `[provides]`, `[requires]`; one `[lang.<name>]` table per language (`runtime`, `command`/`args` or `path`/`entry`/`build`). Old single-`runtime` manifests keep working |
| Choosing a language | `--lang <name>`; else the compiled build for this machine, then `node`, then `python`; install says which it took |
| Install by runtime | compiled: `<id>-<version>-<lang>-<target>.zip` from the release + `checksums.txt`, never built; `node`: clone (or an `-any.zip`), lockfile install with scripts off, the `build` step after consent; `python`: pinned requirements; `wasm` / `none`: files |
| Where the manifest is read | From the release (`<id>-<version>-orrery.toml` asset), so a private source repo needs no token. A repo without releases is cloned. Private repos with a token: later |
| Built-ins | Still in the Orrery archive; also published as release zips on `harness-vX.Y.Z` in `orrery-releases` and listed `"builtin": true`; update with Orrery only |
| Managing | Browse, install, load/unload, remove (configuration kept unless asked), update: the same in the CLI, `/extensions`, the ADE and the chat. The agent may suggest; the person confirms |
| The ADE | Its page is **Add-ons**: Extensions (the harness's) and IDE add-ons (language servers, grammars) |
| Our JS / Python examples | Stay in this repo and ship as `-any` release zips; no separate repositories |

## Impact check

| | |
|---|---|
| **Levels** | Extensions (manifest `[lang.*]`, install sources, remove with kept config); UI (`/extensions`, Add-ons, the chat, the site); Release (zips, manifests, `builtin` entries) |
| **Invariants** | Consent is the host's: installing, removing and a build step always ask. Config is the setup: load, unload and remove are config or file changes |
| **Decisions amended** | 0065 §4 (a build step may run after consent), 0097 (`builtin`, `added`/`updated`, the stats file; `github:` of a compiled extension means its release) |
| **Breaks** | Nothing: today's sources, manifests and installed extensions keep working |

**UX check.** First seen: the list, searchable, newest or recently updated first. Waiting: a cached
copy shows at once, then refreshes. Failure: list unreachable says so with the URL and a retry; an
install names the step that failed and its fix. Empty: no entries yet says how to list one. 80 and
40 columns and no colour for `/extensions`. Compared with VS Code's extensions view and pi.dev's
packages: we keep configuration on remove and ask grants before anything runs; downloads come later.

## Waves

### Wave 0 · Paper and design
- [x] **W0.1 Decision** 0098 (with §1 one manifest and §5 listing first folded in); `vision.md` row; 0065 and 0097 status lines.
- [x] **W0.2 Mockups**, not built: `H2-Sessions-40-extensions-manage` (TUI `/extensions`),
  `App-05-Extensions` as Add-ons, `ADE-18-chat-extensions`, `Phone-05-chat-extensions`.
- [ ] **W0.3 Mockup follow-ups**: the site and `/extensions` boards show tags, `added` / `updated`,
  sort by them, and the "Comes with Orrery" badge (Landing-03/04, H2-Sessions-40).

### Wave 1 · Listed and searched (now)
- [ ] **W1.1 The list's schema** gains optional `added`, `updated`, `builtin`; the orrery-releases
  CI check and readme (PR #1) say so; `orrery-registry`'s list parser accepts them.
- [ ] **W1.2 The site** (`/extensions/`): search by name, description, author and tags; filter by
  tag; sort by added / updated / name; show the dates; read `extensions-stats.json` when present
  (downloads, last release) and show nothing when absent.
- [ ] **W1.3 The CLI**: `orrery ext browse [query] [--tag t] [--sort added|updated|name] [--json]`
  over the same list (cached, offline from the last copy).
- [ ] **W1.4 `/extensions` Available tab** in the TUI: the same list and search, read-only for
  now (install arrives in Wave 3).

### Wave 2 · One manifest, install by language
- [ ] **W2.1** `[lang.<name>]` in the manifest (`orrery-ext-api`), additive; `--lang`; the choice
  order; `orrery ext test` per language.
- [ ] **W2.2** Compiled: read `<id>-<version>-orrery.toml` from the release, download the
  `<lang>-<target>` zip, verify `checksums.txt`, unpack; refusals name the targets that exist.
- [ ] **W2.3** Node / Python: `-any.zip` or clone; lockfile install with scripts off; the `build`
  step after consent.
- [ ] **W2.4** A template workflow for authors (build matrix, zips, manifest asset, checksums).

### Wave 3 · Built-ins published, managed everywhere
- [ ] **W3.1** The harness release uploads each built-in's zips and manifest to `harness-vX.Y.Z`
  and writes their `builtin` entries into `extensions.json`; our JS / Python examples as `-any`
  zips.
- [ ] **W3.2** Install refuses a built-in at another version than the running Orrery.
- [ ] **W3.3** CLI `orrery ext install|load|unload|remove [--config]|update`; remove keeps
  `[extensions.<id>]` unless `--config`; reinstall picks it back up.
- [ ] **W3.4** TUI `/extensions`: the five acts, as the mockups.
- [ ] **W3.5** The same acts as client requests on the wire; the ADE's **Add-ons** (rename with
  aliases; paired pull request) and the chat (browse, install, the agent's suggestion through
  consent).

### Later (not in this plan)
- The statistics bot writing `extensions-stats.json` (daily snapshots of release and npm
  downloads, last release).
- Private repositories with a token.
- Keyword discovery of unlisted packages (an "unreviewed" section), if ever.

### Wave 4 · Docs and proof
- [ ] **W4.1** docs-site: finding extensions, the manifest's `[lang.*]`, publishing a compiled
  extension (the zip format), managing extensions, Add-ons; each with Limits.
- [ ] **W4.2** Proof in both modes: ConPTY (`/extensions` at 80 and 40), `orrery ext … --json`,
  `serve` + `attach`.

## Open questions

- Which built-ins stay in the archive and which install on demand (providers, `lsp`, `graders`);
  whether `fixture` stops shipping to users.
- The exact target list for release zips.
- Whether a JS or Python extension without a lockfile is refused or installed with a warning.
- From the mockups: consent after download and verify, before dependencies (proposed); the
  agent's suggest tool named `ext.suggest` (proposed); renaming the board file to Add-ons.

## Risks

- A JS build step runs code at install, after consent; its dependencies are the author's.
- About 100 release zips per harness release.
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

## State

2026-11-01: decision 0098 written and settled; mockups drawn. Wave 1 (listing and search) is next.
Nothing built.
