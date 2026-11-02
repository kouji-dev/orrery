# 0106 · Extension sources, and local installs checked like a release

**Status.** accepted · 2026-11-02 (the user, in session)
**Date.** 2026-11-02
**Amends.** decision [0104](0104-one-extension-zip-discovery-and-install-from-a-repo.md) §6 (Orrery's
own extensions resolve only against `orrery-releases`) and §8 (the install steps).

## Context

- A dev build tested beside an installed Orrery (its own home, `ORRERY_HOME`) needs Orrery's own
  extensions from the build, not from GitHub: a version between releases has no release.
- Copying every built extension into the dev home made it unlike a user's home: a user has only
  what was installed, by the first run or by hand.
- `orrery install <path>` copied a folder with fewer checks than a release zip gets, so a local
  install proved less than an install from a release.

## Decision

1. **`[registry] extensionSources`** is a list of folders, each holding extension folders
   (`<id>/orrery.toml`, what `cargo xtask dev-extensions --shipped --no-install` stages in
   `<target>/<profile>/extensions/`). When it is set, Orrery's own ids resolve to the first folder
   that has them (the first run's defaults, `orrery install <id>`, `orrery install relay`, updates),
   and the list (`/extensions`, `orrery ext browse`) takes Orrery's own entries from there; third
   parties' entries still come from `extensions.json`. Unset, nothing changes: `orrery-releases` at
   `harness-v<version>`.
2. **A dev build is set up by its scripts, not by copying.** `pnpm orrery:build` builds and stages
   only; `pnpm orrery:dev` adds `extensionSources = ["<target>/<profile>/extensions"]` to the dev
   home's `config.toml` when the key is missing, and writes nothing else. Its first run then
   installs the defaults from the build through the ordinary install.
3. **`orrery install <path>` is checked like a release install,** for a path absolute or relative:
   - an extension folder: the manifest parses (unknown fields warned), its `api` is not newer than
     the running Orrery, the program its `[process]` names exists, the language chosen exists;
   - a release zip: the same, and the name must match the manifest's id, version, language and
     target, and the hash a `SHA256SUMS` beside it when there is one;
   - a folder of extensions: `<path>#<id>` picks one; without `#id` the error lists the ids.
   Consent comes before anything runs; the source is recorded as `path:<absolute path>` with its
   version (0104 §8).

## Consequences

- A dev first run takes the same steps as a user's; only where the files come from differs.
- `extensionSources` serves a mirror or an offline machine too: a folder of extension folders.
- Drawbacks:
  - A folder has no `SHA256SUMS`, so an install from a folder is not hash-checked; a zip is, when
    `SHA256SUMS` sits beside it.
  - After a rebuild the dev home keeps its installed copies until they are reinstalled or updated,
    as a user's do between releases.
- Limits:
  - Only Orrery's own ids resolve through `extensionSources`; a third party's id still resolves
    through its list entry.
  - A path recorded as a source must stay where it is for `orrery update` to find it again.

## Open questions

- None.
