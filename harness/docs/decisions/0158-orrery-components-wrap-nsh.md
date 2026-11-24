# 0158 · Orrery's components wrap nsh's, and every view draws with them

**Status.** accepted · 2026-11-22 (the user, in session: Orrery's own component set, themed to the ADE's graphite
palette, wrapping nsh's components, exported from `@getorrery/app/ui` so the shell and every view reuse them)
**Date.** 2026-11-22
**Amends.** decision [0143](0143-the-client-runtime-getorrery-app.md) §6 (`@getorrery/app/ui` is no longer the nsh
components re-exported alone); decision [0157](0157-a-view-may-be-written-in-rust.md) (a Rust view's element names
resolve against the same module)

## Context

- `@getorrery/app/ui` re-exported nsh and nsh/base. A view drew with nsh's defaults; the shell drew its buttons, key
  chips, badges and tabs from its own private pieces (`ui/panels.tsx`, `ui/chrome.tsx`) in the board's graphite
  palette. A view and the shell beside it looked like two products.
- Each view that wanted the board's look copied its colours (the Files view's git mark colours) and its own mono
  rule, and the Files tree had to redraw nsh's Tree row to show one arrow, not two.

## Decision

1. **One module, `harness/clients/app/ui/sdk/ui.tsx`,** is `@getorrery/app/ui` for every JSX view and is imported by
   the shell as `./sdk/ui.js`. It exports `palette` (the board's tokens), `colour()` and `tone(token)`, and the
   components: `Button` (primary, secondary, danger, ghost), `IconButton`, `Close`, `Kbd`, `Badge`, `Chip`, `Tabs`,
   `Tab`, `Toggle` (segmented), `Row`, `Section`, `StatusMark`, `Notice`, `Field`, `Divider`/`Rule`, `Muted`, `Dim`,
   `Tree`.
2. **They wrap nsh's components** (`Text`, `View`, `Input`, `Tree`); nothing is drawn outside nsh.
3. **Every nsh name stays exported.** Where Orrery and nsh name the same thing (`Button`, `Tabs`, `Tab`, `Toggle`,
   `Tree`), Orrery's wins; `keymap`, the one name `nsh` and `nsh/base` both export, is named once.
4. **One colour setting.** `colour()` is the shell's `mono` parameter in the shell and the app's `theme.colour` in a
   view; without colour every tint is dropped, a button reads `[Label]`, a selection is bold, and every component's
   glyph says what its colour said.
5. **A Rust view draws with the same names.** `ui/tree.tsx` resolves an element's `kind` against this module, so a
   Rust view emits `Button {kind: "primary"}`, `StatusMark`, `Toggle`, `Row` or `Section` as a JSX view writes them.
6. **The npm package declares them.** `@getorrery/app/ui` in `harness/clients/app-sdk-ts` carries their types;
   inside the app the module is the app's own, so the two are kept in step.
7. **In true colour the client draws the design system's page.** nsh's terminal backend draws an app's colours in
   the terminal's theme. The terminal client tells nsh its page is the design's (`--term-bg`, `--ink`), so nsh's
   grays are steps over it, and a last pass on each frame (`tui::graphite`) paints that page and ink where nsh
   left the terminal's defaults, the design's colour for each ANSI accent, the solid primary for nsh's tint
   of it, and the design's two greys for nsh's two fades of the ink: `--ink-3` for its secondary text, `--ink-4`
   for its faint text and for its lines (rules, frames). nsh is not copied or patched. With 256 or 16 colours,
   and without colour, nsh's mapping stands.

## Consequences

- The shell's Button, Kbd, Badge and inner tabs come from the module; the boards' Components section
  (`design/ade-terminal`) draws every component in each state, with and without colour.
- `nsh/base`'s own `Button`, `Tabs`, `Tab`, `Toggle` are no longer reachable from `@getorrery/app/ui`; a view that
  wants nsh's exact behaviour (its `pressed`, its `value`/`onChange` tabs) cannot have it there. `Tree` keeps nsh's
  props: a `renderItem` of the view's own still draws the row.
- Limits:
  - A component nsh lacks cannot be invented in a view (decision 0091): a new one is added here, in the app, and
    then in the npm typings.
  - Mono: the colour setting is read when the shell starts; a view's follows the app's state. A Rust view's block
    draws in colour until the app's state reaches it.
  - Rust names: a `kind` this module does not export is drawn as its text and children with "(X is not a component
    this ADE draws)". Props are JSON: a Rust view cannot pass `Tree`'s `mark` or `renderItem` functions, or a
    `Row`'s `trailing` element; a `Row`'s `trailing` spans (`[["+8", "ok"]]`) are JSON, so it can send those.
  - Greys: a terminal has two greys under the ink, the design three. `--ink-2` (a description, an inactive
    tab's name) is drawn as `--ink-3`. `--ink-4` goes in darker than its token so nsh reads it as faint on every
    ground; an app colour that happens to equal one of nsh's three fades is redrawn as the token too.
  - A row's press is on its text, not its box: nsh draws a pressable box that has a fill as a control (its text
    in the fill's hue, bold), which a selected row must not be.
  - Cells: every component is one row of 8 × 16-point cells; `Divider` draws `width` cells (80 when not given), it
    does not stretch.
  - A renamed prop breaks views: names and props are an API from here on.

## Open questions

- Whether `nsh/base`'s shadowed components should be reachable under another name (`NshButton`), if a view asks.
