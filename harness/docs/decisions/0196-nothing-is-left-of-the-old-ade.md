# 0196 · Nothing is left of the old ADE but what people's setup needs

**Status.** accepted · 2026-12-24 (the user, in session: "get rid of everything related to the ADE, the old one … and
also the ADE as a terminal")
**Date.** 2026-12-24
**Amends.** decision [0195](0195-the-desktop-app-replaces-orrery-ade.md) (what stayed on record goes too); platform
decision [0040](../../../docs/decisions/0040-the-ade-is-the-orrery-app.md) (releases no longer touch
`kouji-dev/orrery-ade`)

## Context

- Decision 0195 removed `orrery --ade`. Pages, mockups, scripts and a release step for the frozen
  `kouji-dev/orrery-ade` were still here, and a harness release still tried to open a pull request there.

## Decision

1. **Removed:** `docs-site/ade/` (its addresses redirect to the desktop app's pages), `design/ade-terminal/`,
   `pnpm ade:link`, the step that bumped `@getorrery/*` in `orrery-ade` (the npm workflow and the local release).
2. **Renamed:** `pnpm ade:try` is `pnpm desktop:try`. Text that said "the ADE" for today's app says "the desktop app".
3. **Kept, because installed apps or a person's data depend on it:**
   - `config-ade.toml`: the desktop app's setup file;
   - `orrery ade import` and "Coming from Orrery ADE": an old ADE still updates itself into the desktop app, and this is
     how its projects come over. The desktop app also runs `ade import --help` to tell whether an `orrery` is recent
     enough;
   - `ade-mac-latest.json`: the address installed Mac apps read for updates;
   - the installer's removal of `orrery-ade.exe`, and the updater's signing key;
   - `design/ade/`: the boards the desktop app is drawn from.
4. Older decisions and plans keep their words: they are the record. A path they name may be gone; git has it.

## Consequences

**Limits.**
- Links in decisions 0140 to 0162 to `design/ade-terminal` no longer open.
- An `orrery-ade` checkout can no longer run on this checkout's packages.

## Open questions

- When the importer and `config-ade.toml`'s name go. Both need a migration in a desktop release first.
