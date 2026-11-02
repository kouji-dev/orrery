# 0104 · One extension zip, discovery from the list, install from a repository

**Status.** accepted · 2026-11-02 (the user, in session). Written, re-shaped and settled the same day,
before it was committed: the zip name's order, the target only for compiled languages, the manifest
only inside the zip, the relay as a hidden extension and the repository scan were each answered and
are folded in here. §2 and §10's four defaults (no `crate:`, compiled never built, Python as a zip,
unknown fields warned) were proposed and taken as written; a later decision may revisit any of them.
**Amended by** [0106](0106-extension-sources-and-validated-local-installs.md) (§6: `extensionSources`; §8: local installs checked like a release).
**Date.** 2026-11-02
**Amends.** decision [0098](0098-install-by-runtime-and-managing-extensions.md) §1 (the zip's name, its
checksum file, multi-extension repositories, the `crate:` source) and §2 (built-ins are published as
separate zips, no longer inside the Orrery archive); decision
[0097](0097-the-index-lives-in-orrery-releases.md) (the list's CI checks an entry against its source; a
hidden extension is never listed); decision [0099](0099-everything-that-runs-is-an-extension.md) §1
(the relay is an extension) and §8 (what a release zip is); decision
[0069](0069-extensions-live-in-dot-orrery.md) §3 (installers no longer copy extensions); plan 43 W2.2,
W2.4 and W3.1 (built in [plan 46](../plans/46-separate-releases-and-defaults.md)).

## Context

- harness-v0.2.1 ships one archive per target with `orrery`, `orrery-relay` and every shipped
  extension inside (71 MB); `extensions.json` is empty; nothing says which extensions a release holds.
- `orrery install` knows a full git clone, a crate's *source*, an npm tarball and a path. Nothing
  installs a release zip, the route 0098 made the main one, and nothing builds a crate's source.
- The manifest parser rejects unknown fields, so a manifest from a newer Orrery breaks an older one
  ("unknown field `channel`", seen 2026-11-02), and it reads neither `[lang.*]` (0098) nor `hidden`.
- 0098 named zips with `native`, which in the manifest means "compiled into the harness"; Orrery's
  Rust extensions are `runtime = "process"`.
- Extensions are written in Rust, Node, Python, WebAssembly or no code at all: only compiled ones need
  a build per platform.

## Decision

1. **One artifact: the extension zip.**
   - Its name is `<id>-<version>[-<target>]-<lang>.zip`: `git-0.2.1-x86_64-pc-windows-msvc-rust.zip`,
     `jira-0.4.0-node.zip`, `theme-1.0.0-wasm.zip`.
   - `<lang>` is the `[lang.<name>]` key (`rust`, `go`, `node`, `python`, `wasm`, `none`), never a
     runtime. `<target>` is present **only** for a compiled language (one zip per target Orrery ships
     for, 0099 §8); every other language has one zip for every platform.
   - Read from the right: `<lang>` is after the last `-`; `<version>` is the first segment that is a
     semver; `<id>` is before it; `<target>` is what sits between.
   - Inside: `orrery.toml` at the root and the program (a binary, a Node bundle with its dependencies
     inside, a component, files). **The manifest exists only inside the zip.**
   - Next to the zips, one `SHA256SUMS` per release covers them all.
   - Rules that keep names unambiguous: an id is never a semver; a `<lang>` and a pre-release
     (`1.0.0-beta.1`) never contain `-`.
2. **What each language ships.**

   | Language | Release asset | Also |
   |---|---|---|
   | compiled (`rust`, `go`, … with `runtime = "process"`) | one zip per target | never built on install: no zip for this machine is refused, naming the targets that exist and the repository |
   | `node` | one zip (a bundle: nothing is installed) | `npm:<pkg>` carrying the same bundle and `orrery.toml` |
   | `python` | one zip (pinned requirements) | a sparse clone with a lockfile when the repository has no release (0098) |
   | `wasm`, `none` | one zip | — |

   `crate:` is no longer an install source: a crate is source, and a runnable extension is never built
   on install. crates.io keeps the SDK crates (0099 §3).
3. **Where zips live.** An author's own GitHub releases, under any tag: one release may carry several
   extensions, since the names carry their versions. Orrery's own are on `kouji-dev/orrery-releases`,
   release `harness-vX.Y.Z`: `orrery-<v>-<target>` (the `orrery` binary only), one zip per extension it
   carries, `SHA256SUMS`, and `harness-latest.json` (the binary only, unchanged).
4. **The relay is an extension, flagged hidden.** It ships as `relay-<v>-<target>-rust.zip`, its
   manifest says `[extension] hidden = true`, `orrery install relay` installs it, and the installers'
   `ORRERY_WITH_RELAY` use that. The relay container image is unchanged.
5. **Browsing is the list only.** `extensions.json` (0097) is what `/extensions`, the site,
   `orrery ext browse`, the ADE's Add-ons and the chat show.
   - A third party is listed by a pull request, as today; the list's CI now also scans the entry's
     source (§7) and fails when it holds no validly named zip and no manifest in its code.
   - Orrery's release writes each built-in's entry (`"builtin": true`, its kinds, the release's
     version), read from the manifests it packs.
   - A hidden extension is never written to the list, never shown, never suggested.
6. **Install takes one of four forms, all through one resolver.**

   | Typed | Resolves to |
   |---|---|
   | `orrery install <id>[@version]` | its list entry's `source`, then as below |
   | `orrery install github:owner/repo[#id][@version]` or a GitHub URL | a repository scan (§7) |
   | `orrery install npm:<pkg>` | a Node bundle from npm |
   | `orrery install <path>` | a folder on this machine (`--link` to use it in place) |

   Orrery's own (the first-run defaults of [0103](0103-the-defaults-install-on-first-run.md),
   `orrery install relay`, reinstalling a built-in) resolve by scanning `orrery-releases` at
   `harness-v<the running version>`: a built-in never installs at another version (0098 §2).
7. **The repository scan, without downloading a zip.**
   - **Releases**: the release list's asset names, parsed by §1, give each extension's versions,
     targets and language; `SHA256SUMS` gives their hashes.
   - **Code**: the default branch's file tree (one listing) finds every `orrery.toml`, each read raw,
     so a repository with several extensions needs nothing extra; each manifest's `[lang.*]` tables
     give its languages.
   - **Joined**, per extension: the newest released version for this machine (its target, else the
     platform-free zip), or "in the code, not released" (installable from source for `node` and
     `python` only, §2), or "released, no longer in the code" (still installable at its version).
   - Several extensions found: the person picks (`#id`, or the batch selection of 0100).
   - Unauthenticated, GitHub allows 60 requests an hour; a token (`gh` auth or `GITHUB_TOKEN`, never
     stored by Orrery) raises it and opens a private repository.
8. **The install steps are the same for every language** (one installer per language, 0099 §4):
   resolve; download; check the hash against `SHA256SUMS`; read `orrery.toml` from the zip and refuse
   if its id, version, language or target differs from the name; consent, after download and verify
   (0099 §6, batched by 0100); unpack into `~/.orrery/extensions/<id>`; record source and version in
   `config.toml`; load. Nothing runs before consent.
9. **Updates.** A listed extension: its list version is newer. One installed from a repository: a scan
   finds a newer released version. A built-in: only with Orrery.
10. **Manifests evolve without breaking older Orrery.** A manifest names its protocol
    (`api = "orrery-ext/N"`). Within one `N`, fields are added, never changed: an Orrery that meets a
    field it does not know warns and ignores it. A manifest with a newer `N` than the running Orrery
    is refused with "needs Orrery ≥ X" and how to update, never a parse error.
11. **Publishing stays the author's.** A template GitHub workflow builds each `[lang.*]` (per target
    when compiled), names the zips, writes `SHA256SUMS` and uploads the release; `npm publish` is
    optional for Node. `orrery ext pack` checks a manifest and writes a correctly named zip locally;
    it only packs (`orrery publish` stays removed, 0097).

## Consequences

- The Orrery download is the binary; a first run fetches only the defaults (0103).
- Any GitHub repository with Orrery extensions installs from its URL, built-ins included, by one
  resolver; browsing stays one curated list.
- Drawbacks:
  - More release assets: one zip per target per compiled extension, one per other extension.
  - The repository scan depends on GitHub's API and its rate limit; another host needs its own scan.
  - Removing `crate:` drops a route nobody could use for a runnable extension, and its docs go.
- Limits:
  - Hidden means unlisted, not secret: anyone reading a release's assets can see it.
  - Installs from before this decision keep extensions unpacked beside an old `orrery` until they
    reinstall.
  - A compiled extension with no zip for a machine cannot be installed there.

## Open questions

- None. §2's no-`crate:`, compiled-never-built and Python-as-a-zip, and §10's warn-and-ignore, were
  taken as proposed; any can be reopened by a later decision.
