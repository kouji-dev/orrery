# 0123 · Our catalog, written from scratch in A2UI's catalog format

**Status.** proposed · 2026-11-07 (from the user's session; accepted when the user validates [plan 50](../plans/50-a2ui-surfaces-and-mods.md))
**Date.** 2026-11-07
**Amends.** supersedes decision [0094](0094-the-catalog-orrery-1.md); decision
[0090](0090-chart-raster-and-image.md) (its kinds keep their meaning under the names below);
decision [0093](0093-your-own-client-from-our-libraries.md) §3 (a component type of your own lives
in a catalog of your own); decision [0002](0002-declarative-ui-tree.md) §2 (the vocabulary is this
catalog, and still grows only by decision)

## Context

- [Decision 0122](0122-a2ui-is-the-ui-format.md) makes A2UI the format. A2UI ships a basic catalog
  (18 components, 14 functions) for getting started and expects a product to define its own.
- The basic catalog does not fit ours. It has no table, diff, code, tree, stat or callout; its
  `Text` has no heading styles; and it brings Modal, Video and AudioPlayer, which decision 0094
  kept out on purpose.
- A2UI resolves every component against one catalog, with no fallback between catalogs: an agent
  that knows only the basic catalog draws nothing on a client that does not take it. ACP agents
  send no A2UI at all.
- The user chose to write ours from scratch, base components included.

## Decision

1. **One catalog of ours, in A2UI's format.** `https://getorrery.dev/a2ui/catalog/v1.json` is an
   A2UI catalog definition: `catalogId`, `components` (one JSON Schema each), `functions`, and
   `instructions` that tell a model how to compose. It is generated from the types in
   `orrery-proto`, so there is one source.
2. **Names are PascalCase, and the basic catalog's where we overlap.** A component that means the
   same as one in A2UI's basic catalog keeps that name and those props, and adds ours as optional
   props. A surface written for the basic catalog then differs, for those components, only by its
   `catalogId`.
3. **The components (33).**

   | Group | Components |
   |---|---|
   | Layout | `Row` (+ `gap`, `wrap`, `maxRows`), `Column` (+ `gap`), `Card` (+ `title`; was `box`), `Tabs`, `Collapsible`, `Divider` (+ `label`), `Show` (new) |
   | Text | `Text` (+ inline `spans`), `Heading`, `Link`, `Badge`, `Callout`, `KeyValue` (was `kv`), `Code`, `Markdown` |
   | Data | `Table`, `List` (+ `style`: bullet, number, select), `Tree`, `Stream`, `Chart`, `Stat`, `Task` |
   | Inputs | `Button` (+ a `danger` variant), `TextField` (was `textarea`, and `form`'s text and number fields), `CheckBox` and `ChoicePicker` (were `form`'s check, toggle, choice and radio fields), `Question`, `Progress` |
   | Media | `Image`, `Raster` |
   | Agent and dev | `Files`, `Diff`, `Command` |

   `form` is gone: inputs stand alone and write to the surface's data model, and a `Button`
   submits by reading them ([decision 0122](0122-a2ui-is-the-ui-format.md) §4). `custom` is gone:
   see 7.
4. **`Show` replaces `visible`.** An A2UI component has no visibility field (its common fields are
   `id`, `catalogId`, `accessibility` and `metadata`). `Show {when, child}` draws its child only
   while `when` is true. A hidden child takes no space and no keys and is left out of the text
   form; its inputs keep their values in the data model.
5. **Functions.** A2UI's names where the meaning is the same: `formatString`, `formatNumber`,
   `formatDate`, `pluralize`, `and`, `or`, `not`, `openUrl` (it opens through the host, showing
   the real target), and the checks `required`, `regex`, `length`, `numeric`, `email`. Ours: `eq`,
   `ne`, `gt`, `ge`, `lt`, `le`, `in`, `empty`, `if`, `formatDuration`, `formatBytes`,
   `formatPercent`, `formatRelative`.
6. **Decision 0094's bar and rules carry over.**
   - Every component has a props schema, a text form, fixtures at 80 and 40 columns and without
     colour, and its keys, and every first-party client draws it before it is in the catalog.
   - Links and file references open through the host; nothing reaches the clipboard without a key
     the person pressed; nothing stands for a tool's state, an approval or anything the host
     speaks for (invariant 12).
   - Kept out on purpose: Modal, Video and AudioPlayer (placements own what opens over the screen,
     and a terminal cannot play media), Tier 1, input capture, file pickers.
   - Next, each by its own decision: Icon, Slider, DateTimeInput, and the rest of decision 0094 §6.
7. **A component type of your own lives in a catalog of your own,** with its own id, drawn by your
   own client (decision 0093). Its sender gives a fallback from this catalog
   ([decision 0122](0122-a2ui-is-the-ui-format.md) §5); every other client draws the fallback,
   then the text form.
8. **Versioned and additive.** A new component, prop or function is added to `v1`. Only a breaking
   change makes `v2`. A client says which catalogs it draws.

## Consequences

- `orrery-proto`: the 33 ids, the new props, `Show` and the functions. A generator writes
  `catalog.json`, and a test checks it against A2UI's `catalog_definition.json`.
- Every first-party client draws `Show`, `CheckBox`, `ChoicePicker` and a standalone `TextField`.
  The other components are renamed, and their drawing does not change.
- The site publishes the catalog at its URL with each release.
- `design/`: the catalog boards take the new names; the inputs get new boards.
- Drawbacks:
  - An agent that knows only A2UI's basic catalog draws nothing here until an alias exists (open
    question).
  - Splitting `form` changes how the extensions that ask for input, such as providers' setup
    flows, are written.
  - 33 components in each of three first-party clients stays the largest cost of the UI.

## Open questions

- An alias that accepts A2UI's basic catalog id and maps its 18 components onto ours: 12 match by
  name, and Modal, Video, AudioPlayer, Icon, Slider and DateTimeInput would draw their text form.
- A `Form` wrapper that submits several inputs at once, if extensions miss it.
