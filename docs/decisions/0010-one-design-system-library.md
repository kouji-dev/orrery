# 0010 · One design system, shipped as two shared packages

**Status.** accepted, settled with the user on 2026-10-13/14
**Date.** 2026-10-14
**Amends.** nothing; it replaces per-app copies of tokens and kouji-ui overrides (plan [08](../plans/08-shared-design-system.md)).

## Context

The ADE, Orrery Cloud (web + phone), `@orrery/chat` and the landing page each carried their own copy of the
tokens and of the kouji-ui overrides. The values were the same, but surfaces, dialogs, buttons and states drifted.
The design canvas was moved first onto one shared system (`design/system/`, commit 6257ab6); the apps follow.

## Decision

1. **`@orrery/styles`** (`ui/styles/`): the only place tokens, base, layout, component classes and the
   kouji-ui overrides are defined. Graphite and Paper, Cloud's surface roles (main on `--bg`; chrome, cards and
   dialogs on `--panel`). It also exports the token values to JS (`tokens.ts`) so non-CSS clients (Ink, the
   chat's code ground, Monaco) read the same colours.
2. **`@orrery/ui`** (`ui/angular/`): the shared Angular components every Angular app composes: icon, status
   dot/pill, badge, chip, kbd, mark, dialog shell, sheet, setting row, segmented, search pill, empty/loading
   states, file tree (tree/flat, VCS colours), diff and code with syntax highlighting. Built on kouji-ui where
   kouji-ui has the primitive; Orrery compositions live here, not in an app.
3. **Every front end consumes them:** the ADE, Cloud web/phone, `@orrery/chat`, the landing page (CSS only).
   An app defines no token and overrides no kouji-ui selector of its own; it keeps only page layout.
4. **The terminal clients** (Ink, ratatui) take their colours from the same token values; they do not use
   the CSS.
5. **The canvas mirrors the package:** `design/system/` is the canvas copy of `@orrery/styles`; a change to
   one is made in the other in the same change.

## Consequences

Visual changes are made once. App style sheets shrink to layout. A token or component change needs a check of
every consumer (the screenshot and e2e specs of the screens it touches).

## Open questions

None.
