# 0190 · Menus have names, and extensions add items to the app's

**Status.** accepted
**Date.** 2026-12-16
**Amends.** nothing; decision 0091 holds (extensions compose, never draw).


## Context

A context menu is a list of entries built in code and opened by one element's right-click. The app has six
(a session, a folder, a session tab, a view's tab in a pane, the tab overflow, the caret); Files, Changes and the
git graph build their own with the kit. No menu has a name, and nothing outside can add to one.

## Decision

1. **A menu is**: an identifier, a subject (the typed thing pressed: a session, a folder, a path), an owner who
   builds its items and their order, and items others add.
2. **The app's menus are named** `app.<name>`: `app.session`, `app.folder`, `app.tab`, `app.pane-tab`,
   `app.overflow`, `app.caret`. The list is documented; a new app menu gets its name in the same change.
3. **An extension adds items in its manifest**: `[[menu]]` with `on` (one identifier, a list, or `app.*`),
   `title`, `icon`, `action` (decision 0186) and an optional fixed `when`. The app fills the action's input from
   the subject.
4. **Added items sit in their own group at the bottom**, under a rule, icon then text, in the order the
   extensions are listed. There is no limit on how many. No item hides, replaces or moves the owner's.
5. **A menu inside an extension's view cannot be added to**, unless that view publishes it under
   `<extension>.<name>` with its subject. Published, it follows §3 and §4.
6. **Items come from manifests only**, so a menu opens without asking any extension; an item whose action cannot
   run (its extension stopped) says so and how to start it.
7. **A client with no context menu** (the terminal ADE) shows the same actions in its command palette: the one
   fallback order of decision 0091.

## Consequences

- A small menu layer in the kit and the shell (`menus.ts` already holds the app's six in one place); the kit gives
  a view the call to publish one.
- **No limit means a long menu** with many extensions installed: it scrolls when it is taller than the window.
- `when` is fixed (a file type, a session's agent): an item cannot grey out from live state.
- `on = "*"` is not accepted: subjects differ per menu, and an action must fit the subject it is given. `app.*`
  needs an action whose input fits every app menu's subject, else the manifest is refused naming the menu.
- Mockup: an app menu with an added group (`design/desktop`). Docs: `extend/manifest.md`, `extend/views.md`, the
  list of menu names.

## Open questions

- Which views publish first (Files' file menu is the wanted one).
