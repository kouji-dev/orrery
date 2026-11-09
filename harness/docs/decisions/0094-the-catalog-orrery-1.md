# 0094 · The catalog `orrery/1`: what an extension can compose

**Status.** superseded by [0123](0123-our-catalog-in-a2ui-format.md) (our catalog in A2UI's format) · 2026-11-08; accepted 2026-10-31 (the user, in session)
**Date.** 2026-10-31
**Amends.** decision [0002](0002-declarative-ui-tree.md) §2 (the core vocabulary grows, only by
decision); it widens kinds that decisions [0002](0002-declarative-ui-tree.md) and
[0090](0090-chart-raster-and-image.md) made core.

## Context

- Extensions compose and never draw ([decision 0091](0091-ui-ground-rules.md),
  [0092](0092-components-are-structures-bound-to-data.md)), so what they can show is exactly the
  catalog.
- Today an extension can send 15 surface kinds. The host draws four more nodes (`list`, `button`,
  `command`, `collapsible`) that an extension cannot send. Missing entirely is the basic layout and
  text vocabulary that every other catalog starts with: a box, tabs, a divider, a heading, a badge,
  a callout, a link, key-value pairs, a code block, a button.
- [research/catalog-gaps.md](../research/catalog-gaps.md) compared 13 catalogs (ratatui and its
  ecosystem, Ink and @inkjs/ui, Bubbles, Lip Gloss, Textual, A2UI, Empryo's morphs, Claude Code
  mods, Adaptive Cards, MetaMask Snaps, kouji-ui) and rated 91 candidates.

## Decision

1. **`orrery/1` is the catalog.** It holds 32 component ids:
   - 16 that extensions can send today, several widened (`stack` becomes `row` and `column`);
   - 4 nodes the host already draws, now open to extensions (**new** to extensions below);
   - 12 new ones (**new** below).

   | Group | Component | What it is |
   |---|---|---|
   | Layout | `row`, `column` | `stack` by direction, widened with `weight`, `gap`, `wrap`, `maxRows`; `wrap` is what keeps 40 columns readable |
   | | `box` (**new**) | a titled border around children |
   | | `tabs` (**new**) | several views in one place; the selected tab is local to each client |
   | | `collapsible` (**new** to extensions) | the existing node; open or closed is local to each client |
   | | `divider` (**new**) | one line, with an optional label |
   | Text | `text` | widened with inline `spans`: bold, dim, code, a key (`kbd`), a file reference, elapsed time |
   | | `heading` (**new**) | structure that reads without colour |
   | | `link` (**new**) | a PR, a CI run, a doc; opened through the host, which shows the real target |
   | | `badge` (**new**) | status in a word, also inside a table cell |
   | | `callout` (**new**) | info, warning, error, success, each with a glyph; where "the fix" is said |
   | | `kv` (**new**) | key-value pairs that reflow at 40 columns where a table cannot |
   | | `code` (**new**) | a snippet with line numbers and highlighted lines |
   | | `markdown` | as today, streaming |
   | Data | `table` | widened with `align`, column `priority` (which columns go first when narrow), a row `action`, `empty`, `loading` |
   | | `list` (**new** to extensions) | bulleted, numbered or selectable, sending an action; the existing node |
   | | `tree` | widened with a selection action |
   | | `stream` | widened with a `level` and a timestamp per line, for logs |
   | | `chart` | as decision 0090 |
   | | `stat` (**new**) | a label, a value and a change: the number a panel opens on |
   | | `task` | as today; also drawn as a vertical pipeline |
   | Inputs | `button` (**new** to extensions) | one button or a row of them, sending an action; the existing node |
   | | `form` | widened: `placeholder`, `pattern`, `error`; number `min`, `max`, `step`; choice `multi` and a radio style; a toggle style for `bool` |
   | | `textarea` (**new**) | several lines: a commit message, a PR body |
   | | `question` | as today: confirm, or pick one |
   | | `progress` | as today: a bar, or a spinner when the total is unknown |
   | Media | `image`, `raster` | as decision 0090 |
   | Agent and dev | `files` (**new**) | changed files with their status and `+/−`; choosing one shows its `diff` |
   | | `diff` | as today |
   | | `command` (**new** to extensions) | a command, its output, its exit code; the existing node |
   | | `custom` | as today: the door for a type the catalog lacks ([decision 0093](0093-your-own-client-from-our-libraries.md)) |

2. **Every component meets the same bar before it is core:**
   - a props schema (new props camelCase);
   - a text form;
   - fixtures at 80 and 40 columns and without colour;
   - its keys;
   - drawn by every first-party client ([decision 0091](0091-ui-ground-rules.md) rule 7).

   Every data kind takes `empty` and `loading`. Every input takes keys only while focused, never
   takes focus when it arrives, and gives it back on Esc.

3. **Safety rules for the whole catalog:**
   - A link or a file reference opens only through the host, and what is shown is the real target.
   - Nothing reaches the clipboard without a key the person pressed.
   - No component can stand for a tool's state, an approval or anything the host speaks for
     (invariant 12).

4. **Kept out, on purpose** (the reasons are in the research's §4):
   - Tier 1 chrome and anything that speaks for the host: tool cards, approvals.
   - Where things go: modals, drawers, sheets, split panes and toasts are placements or Tier 1.
   - Whatever a terminal cannot draw: video, audio, SVG, web frames, colour pickers.
   - Whatever captures input meant for the prompt: an embedded terminal, an auto-focusing field.
   - File pickers: the file system is the host's, through `@`.

5. **Versioned and additive.** `orrery/1` grows by decision, one row at a time: a new component or a
   new optional prop is a minor addition. Only a breaking change is `orrery/2`. A client says which
   catalog it draws. Anything it lacks falls back node by node, to the sender's fallback and then
   the text form ([decision 0086](0086-tier-2-fallback-then-text.md)).

6. **Next, in v2** (each needs its own row): grid, menu, combobox, pagination and filtering on
   lists and tables, timeline, JSON inspector, slider, date and time, breadcrumbs, copy, stack
   trace, steps, countdown spans, icons, QR code.

## Consequences

- `orrery-proto`: the 12 new kinds, the widened props, `row` and `column` as names for `stack`,
  the four host nodes opened to extensions, one catalog list shared with `orrery-ext-api`, and
  typegen. Old shapes keep working (invariant 10).
- Every first-party client builds the catalog in plan 42's order: ratatui first, then Ink and the
  web shell. kouji-ui already has most of the generic components; tree, diff, code, key-value,
  log, stat and file references are drawn by the web shell itself or proposed to kouji-ui first.
- `design/` gets one board per new or widened component before it is built.
- Drawbacks:
  - 32 components times three first-party clients is the largest part of plan 42.
  - A smaller catalog than Textual's or kouji-ui's: some panels have to wait for v2, or use
    `custom` with a fallback.

## Open questions

- The exact props of each new component, settled by the design pass (plan 42 W0.2) and written in
  the catalog reference.
