# 0150 · What building the ADE's first wave settled

**Status.** accepted · 2026-11-22 (decided in session while building [plan 53](../plans/53-one-product-on-native-shell.md) wave 1)
**Date.** 2026-11-22
**Amends.** decision [0142](0142-an-extension-view-draws-and-runs-its-logic.md) (Consequences: where a view is
recorded; Limits: imports); decision [0144](0144-two-kinds-of-extension-one-list.md) §1 and §3 (the field name; what
counts as Orrery agent); decision [0147](0147-extensions-in-development.md) §2 (how a change is noticed); decision
[0141](0141-one-client-on-native-shell.md) §2 (how JSX reaches the node)

## Context

- Building wave 1 met four facts the decisions did not know: older Orrery builds refuse an `extensions.json` entry
  with a field value they do not know; `SurfaceDecl` is read by `orrery-harness` as a JSON surface; nsh's run-time
  compiler compiles one module at a time; nsh gives each JSX program a host channel, not a native module.

## Decision

1. **A view is recorded apart from JSON surfaces:** `ExtensionManifest.views` (`ViewDecl { entry, place, title }`),
   from `[surface.<id>]` tables that carry `entry`. `[surface.<id>] path` is unchanged and stays in `surfaces`.
2. **`extensions.json` carries `groups`** (`["workspace", "agent"]`), not `kinds`: a new field that older builds
   ignore. `Manifest::kinds()` keeps its name in code.
3. **Commands, keys, clients, elements and placements count as Orrery agent**: they shape how Orrery's agent is
   shown and driven. No installed extension falls in neither group; an old list without `groups` shows its rows
   under "Other".
4. **A view's files are compiled one by one.** A view imports relative files inside its extension's folder and
   `@getorrery/app` (with `/ui`); it cannot import an npm package.
5. **JSX reaches the node through its host channel**, one channel per view; the host fills in `ext` and `surface`.
6. **A linked view's folder is checked every 500 ms** for changes, instead of a file watcher.
7. **The window draws the ADE's own screens first;** views draw in the terminal until the window draws them
   (plan 53, F4).

## Consequences

- `docs-site/extend/views.md` and `docs-site/use/ade.md` state the import rule and the window's limit.

**Limits.**
- Polling a linked folder costs a directory walk every 500 ms per linked extension, only while one is linked.
- An author copies a small library into the folder instead of installing it.

## Open questions

- Bundling a view's npm imports at link and install time.
