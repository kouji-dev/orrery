# Plan 46 · One extension zip, install from a repository, the defaults on first run

**Goal.** Every extension, Orrery's own included, is one zip per language (per target only when
compiled) published apart from the `orrery` binary; `orrery install` takes an id, a GitHub repository,
an npm package or a path through one resolver; the list fills itself with the built-ins; a fresh
`orrery` installs its defaults and opens.
**Covers.** Decisions [0103](../decisions/0103-the-defaults-install-on-first-run.md) and
[0104](../decisions/0104-one-extension-zip-discovery-and-install-from-a-repo.md); replaces plan 43
W2.0–W2.4 and W3.1 (their rules moved into 0104).

## Today (harness-v0.2.1, 2026-11-02)

- One archive per target (71 MB): `orrery`, `orrery-relay` and every shipped extension together.
- `harness-latest.json` names only the `orrery` archive; `extensions.json` is empty.
- `orrery install` knows a full git clone, a crate's source, an npm tarball and a path; no release zip.
- The manifest parser rejects unknown fields and reads neither `[lang.*]` nor `hidden`.

## Steps

### 1 · The manifest (0104 §1, §4, §10)

- [x] `[lang.<name>]` tables (`orrery-ext-api` `RawManifest`), additive: a single top-level `runtime`
  keeps working.
- [x] `[extension] hidden = true`.
- [x] Unknown fields within one `api` warn and are ignored; a newer `api` is refused with "needs
  Orrery ≥ X" and how to update. Tests: an unknown field, a newer `api`, both old shapes.
  (Written; not yet run.) Limits found: an unknown key inside a nested `untagged` value still fails;
  with no top-level `runtime` the default language loads, and choosing another (`--lang`) is step 5.

### 2 · The zip name (0104 §1)

- [x] One parser and one formatter for `<id>-<version>[-<target>]-<lang>.zip` (in `orrery-registry`,
  used by the release through `cargo xtask`), with the ambiguity rules. Table tests: every shipped
  id × target × lang, a Node and a WASM name, pre-releases, rejected names.

### 3 · Packaging (0104 §1, §3, §4)

- [x] `cargo xtask package-extensions` (the one build stays as today): `orrery-<v>-<target>` with the
  binary only; one zip per shipped extension, named by step 2; the relay as
  `relay-<v>-<target>-rust.zip` with `hidden = true`; `SHA256SUMS`. Dry run; a test on the names.
- [x] `harness-release.yml`: package, upload, `SHA256SUMS`; `harness-latest.json` unchanged.

### 4 · The resolver and the repository scan (0104 §6, §7)

- [x] `github:owner/repo[#id][@version]` and GitHub URLs: list releases → parse asset names; list the
  default branch's tree → read every `orrery.toml`; join (released for this machine / in the code
  only / released, no longer in the code). Token from `gh` auth or `GITHUB_TOKEN`, never stored.
- [x] A bare id resolves its list entry's `source` through the same scan.
- [x] Orrery's own resolve against `orrery-releases` at `harness-v<running version>`.
- [x] `crate:` removed as an install source (the error says what replaces it).
- [x] Tests against a local fixture GitHub (recorded release and tree responses): single and
  multi-extension repositories, no release, no zip for this target, hidden ids, a rate-limit answer.

### 5 · The installers (0104 §2, §8; one per language, 0099 §4)

- [x] Compiled: the target's zip; refuse naming the targets that exist and the repository.
- [x] Node: the platform-free zip, or `npm:`; nothing installed.
- [ ] Python: the platform-free zip (done); a sparse clone when there is no release is **not built**: it
  refuses with the routes that work.
- [x] WASM, none: the platform-free zip.
- [x] Every one: hash against `SHA256SUMS`, the manifest in the zip must match the name, consent,
  unpack (done); record source and version as `[extensions.<id>] source`/`version`; batch consent and progress
  (0100) **not built**: several ids in one repository → an error asking for `#id`.

### 6 · The list (0104 §5)

- [x] The release writes each visible built-in's entry (`"builtin": true`, kinds, version) into
  `extensions.json` on `orrery-releases` `main`; hidden ones never.
- [x] The list's CI scans each entry's source and fails with no valid zip and no manifest.
- [ ] Only once steps 4–5 ship: an entry nothing can install is never listed.

### 7 · Defaults on first run (0103)

- [x] A new install creates `~/.orrery/` and `~/.orrery/config.toml` if missing (never overwrites;
  adds only missing keys), installs `session-sqlite`, `ratatui`, `openai-compat` from
  `orrery-releases` at the running version, writes them as the defaults and opens the TUI; the
  person changes any of them later; `run -p` / `--json` skip the
  client. Proofs: `run -p`, `--json`, fresh home, existing config, offline (`tests/first_run.rs`, a
  fixture release). **ConPTY at 80 and 40 not yet run.**
  Amended by decision 0105: `builtin` (the tools) is a default too.
  Built differently from 0103: `session-sqlite` is still linked into `orrery`, so it is not
  installed; `providers.default` is not written (an `openai-compat` with no base URL would stop the
  session opening; `/providers` onboarding sets it); `--provider` skips the provider default.

### 8 · Installers, authors, docs

- [x] `install.sh` / `install.ps1` (`landing/`): the binary only; `ORRERY_WITH_RELAY` → `orrery install relay`
  (fails with a clear message until step 4 ships it; the relay no longer lands on PATH).
- [x] `orrery ext pack` (checks the manifest, writes a correctly named zip) and the authors' template
  workflow (build each `[lang.*]`, per target when compiled; `SHA256SUMS`; release).
- [x] Docs: `extend/install.md` (the four forms, the scan, what the first run fetches),
  `extend/publish.md` (the zip, the template, listing), `extend/manifest.md` (`[lang.*]`, `hidden`,
  `api`), `reference/cli.md` (`install`, `ext pack`), the release page; Limits on each; the `crate:`
  text goes.

### 9 · Extension sources and local installs (decision 0106)

- [ ] `[registry] extensionSources`: Orrery's own ids resolve and list from folders of staged extensions.
- [ ] `orrery install <path>` (folder, release zip, folder `#id`) checked like a release install.
- [x] `pnpm orrery:build` stages only; `pnpm orrery:dev` writes `extensionSources` into the dev home.

### 10 · The first start's progress

- [x] Board 2.41: one line rewritten in place, with the extension, the count, the step and the time;
  plain lines when stderr is not a terminal; one command per extension and the reason once on
  failure; Ctrl+C keeps what finished and exits 130. Proof: `tests/first_run.rs`,
  `tests/conpty/first_start.py`.
- `orrery-cli` links no renderer and no client is installed yet, so the marks are text: a braille
  ring, `✓` and `✗`. Drawing the image mark here would mean linking a rasteriser into the binary.

## Order

1 → 2 → 3 and 4 → 5 → 6 → 7 → 8, in one harness release, so nothing listed or installed by default
is unreachable.

## Risks

- Found while building: only the first 100 releases are read; Linux is always musl; a private
  repository's zips do not download (fetched by browser URL); the list CI skips `npm:` entries.

- GitHub's unauthenticated rate limit (60 an hour): a scan uses a few requests; a token raises it.
- Installs from v0.2.x keep extensions unpacked beside the old `orrery`; the first run of the new
  version installs from the release and ignores them (release notes say so).
- The list's CI reaches GitHub for every entry: it runs on the list's own pull requests only.
- More release assets (one zip per target per compiled extension); no extra build time.

## State

In progress 2026-11-02: steps 1–8 built and tested (unit + CLI); left: ConPTY proof of the first run,
a real release run, the relay's systemd unit path, copying the list CI into orrery-releases.
Docs still on the old layout: `start/install.md`, `reference/environment.md`, `cloud/deploy/relay/README.md` (step 8).

Started Written 2026-11-02 from decisions 0103 and 0104.
