# 0147 · Extensions in development: link a folder, reload on save

**Status.** accepted · 2026-11-22 (the user, in session: "make sure they work in dev mode, like from local")
**Date.** 2026-11-22
**Amends.** decision [0106](0106-extension-sources-and-validated-local-installs.md) (a local install copies; a
link does not)

## Context

- `orrery install ./path` installs a local folder as a copy after validating it (decision 0106). An author
  changing a view would reinstall on every save.
- Some mod systems reload a mod in place on save and keep the last good version when a save breaks it.

## Decision

1. **`orrery ext dev <path>` links a folder** into the extensions of the current home instead of copying it. It is
   validated like an install and asks the same consent.
2. **The app reloads a linked view when its files change**, in place: same tab, same block. A save that fails to
   load keeps the last good view running and shows the error in its block.
3. **A linked extension's process restarts** when its files change.
4. **A linked extension shows `dev`** in every list; a change to its `[requires]` asks the consent again.
5. **`orrery ext dev --off <id>`** removes the link and leaves the folder alone.
6. **The dev home is the same** (decision 0106, `pnpm orrery:dev`): links live in the home in use.

## Consequences

- The extension registry records a link as `{ id, path, dev: true }`.
- `docs-site` gets an authoring page: write a view, link it, see it reload.

**Limits.**
- A link points at a folder on this machine; a remote machine runs its own copy, installed there.
- Reload watches the folder the manifest is in; a view importing files from outside it is not reloaded by them.

## Open questions

- None.
