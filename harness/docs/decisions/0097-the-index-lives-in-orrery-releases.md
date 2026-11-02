# 0097 · The extension list is `extensions.json` in `orrery-releases`, unsigned

**Status.** accepted · 2026-11-01 (the user, in session); amended by [0098](0098-install-by-runtime-and-managing-extensions.md) (`builtin` entries; a `github:` source of a compiled extension is its release) and [0099](0099-everything-that-runs-is-an-extension.md) (entries gain `kinds` and `npm`); amended by [0104](0104-one-extension-zip-discovery-and-install-from-a-repo.md): the list's CI scans each entry's source, and a hidden extension is never listed.
**Date.** 2026-11-01
**Amends.** supersedes decision [0065](0065-extensions-listed-and-verified.md) §1 (the
npm/crates keyword crawl), §2 (the signed public index and `orrery publish`), §3 (bare names
are verified names) and §5 for the public index; 0065 §4 stands. Platform decision
[0027](../../../docs/decisions/0027-repositories-and-builds.md) (no `kouji-dev/orrery-registry`
repository). [Plan 15](../plans/15-registry-supply-chain.md) for the public index only.

## Context

- Decision 0065 planned a signed index in a new `kouji-dev/orrery-registry` repository, served
  at `getorrery.dev/registry/`, entries opened by `orrery publish`, the document re-signed on
  every merge, and a nightly crawl of npm and crates.io for a second "listed" tier.
- None of it went live. The repository was never created, the signing key never made, and
  `ORRERY_KEYS` stayed empty, so a bare name with no index of one's own always failed.
- `kouji-dev/orrery-releases` is already public, already maintainer-only on `main` (rulesets),
  and already serves `harness-latest.json` and `changelog.json` raw.

## Decision

1. **One file.** Orrery's extension list is `extensions.json` at the root of
   `kouji-dev/orrery-releases` `main`, read raw from
   `https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/extensions.json`.
   There is no `registry/` folder, no TOML, no generated index, no signature, and nothing is
   served from `getorrery.dev/registry`.
2. **The shape**, small enough to write by hand:
   ```json
   { "schema": 1,
     "extensions": [
       { "id": "buildgraph", "name": "Buildgraph", "description": "…",
         "author": "<github login>", "source": "npm:orrery-ext-buildgraph",
         "repository": "https://github.com/…", "version": "1.2.0",
         "keywords": ["build"], "capabilities": ["read", "spawn"] } ] }
   ```
   `source` is what `orrery install` takes: `npm:<pkg>`, `crate:<name>`, or a git URL. Every
   field but `keywords` and `capabilities` is required; `id` is unique.
3. **Listing is a pull request.** An author opens a PR into `orrery-releases` `main` adding
   their own entry, with their own description. That is the whole process. CI checks the JSON
   is valid, each entry has the required fields, and the ids are unique; a maintainer merges.
   `orrery publish` is removed.
4. **Trust is who can push, and HTTPS.** Only maintainers push to that `main` (rulesets), and
   the file is fetched over HTTPS. The list is not signed.
5. **A bare name resolves through the list.** `orrery install <id>[@version]` fetches the list
   (cached by ETag, the cached copy offline), finds the entry, and installs its `source` at the
   version asked for, else the listed one, exactly as typing that source would: unpinned, with
   the grant prompt. The fetch is in the audit stream, as before (0065 §4).
6. **A signed index stays for organisations.** `[registry] index` + `key` in the managed or
   user layer, `orrery registry init|add|sign|verify`, `unpinned = "refuse"` and `revoked` are
   unchanged: removing them would break existing managed config. An index location ending in
   `.json` is a list like the public one; anything else is a signed `index.toml`.
7. **Report and remove.** A report is an issue on `orrery-releases`. Delisting is a PR that
   removes the entry.

## Consequences

- `orrery-registry`: `PUBLIC_INDEX` is the raw URL; `list.rs` parses, fetches and resolves the
  list; `ORRERY_KEYS` and the Orrery keyring are gone. `orrery-cli`: `orrery publish` and its
  tests are gone; `install` resolves a bare name through a list.
- `deploy/registry/` (the never-created repository's README, scripts and workflows) is deleted.
  The validation workflow lives in `orrery-releases`.
- The gallery reads the same raw URL.
- Docs: Install and manage, Publish an extension, Grants and the supply chain, the CLI and
  config references.
- **Drawbacks.**
  - No pin: an entry names a source, not a hash. npm and crates.io never reuse a published
    version, but a git `source` on a branch or tag can change under the same entry; only a
    commit sha is reproducible.
  - No review beyond the format check: listed is not audited. The grant prompt and the runtime
    are the protection, as for any `npm:` install.
  - Delisting does not remove an installed copy, and there is no `revoked` list for the public
    list: a person keeps what they installed until they remove it.
  - A compromised maintainer account, or GitHub, can change what a name resolves to. A signed
    index of one's own (6) is the answer for anyone who needs more.
  - Two PRs that each append an entry conflict at the end of the array; the second rebases.
  - `raw.githubusercontent.com` caches for up to about five minutes: a merged entry is not
    installable at once.
  - A bare name is first come, first listed; the maintainer checks a new entry does not take
    another project's name.

## Open questions

- Whether to add an optional `sha256` pin once `orrery install` checks one for an unpinned
  source.
- Whether a gallery crawl of npm/crates.io returns as a separate, clearly-unlisted feed.
