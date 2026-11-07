# 0087 · Placements: panes and the band; the chrome is configurable, not replaceable

**Status.** accepted · 2026-10-31 (the user, in session); §1 and §4 amendments proposed by [0124](0124-mods-a-surface-is-one-json-file.md) (`after.tool` and `after.message`; a pane's mods as tabs)
**Date.** 2026-10-31
**Amends.** invariant 12 (`vision.md` §4); decision [0002](0002-declarative-ui-tree.md) §5 (the
layout's fixed regions); `architecture.md` §6.1 (surfaces seal at `turn.settled`), §6.7
(`Placement`)

## Context

- The layout has fixed regions: banner, thread, dock and input, footer (decision 0002 §5). An
  extension can add a surface to the thread, one status segment (`ui.status`) and toasts
  (`ui.notify`). Nothing can sit beside the thread or above the input.
- `Placement` (`orrery-ext-api/src/view.rs`) already names where a bound surface goes:
  `inline`, `footer`, `hidden`.
- Invariant 12 keeps every Tier 1 element the host's, so nothing can fake the chrome.
- The user wants every part of the UI customisable, and both the agent and the person able to
  open a pane with their own content.

## Decision

1. **Placements.** `Placement` gains three values:

   | Placement | Where |
   |---|---|
   | `inline` | the thread, in order |
   | `footer` | one status segment, latest only (what `ui.status` sets) |
   | `band` | rows above the input, under the dock |
   | `pane.left` · `pane.right` | a column beside the thread |
   | `hidden` | not drawn; still in the audit |

2. **Drawn through the elements every client already draws.** A pane is a region of `layout`;
   the band is rows of `dock`. No new element id, so no client manifest stops being valid
   (invariant 10). Every client must draw the new shapes, proven by conformance fixtures, as
   plan 40 did for status segments. How a client draws them is its own (decision 0002 §5): a
   column in a terminal, a drawer or a sheet on a phone. **A pane is a sticky, full-height
   column:** from the top of the screen down to the footer, beside everything else. The banner,
   the thread, the band, the dock and the input stay in the thread's column (the input never
   runs under a pane), and the footer runs across the full width under both.
3. **A placed surface belongs to the session.** Outside `inline`, a surface is not sealed at
   `turn.settled` (`architecture.md` §6.1). Its sender may replace it, by id, for as long as the
   session lives.
4. **Several surfaces in one placement stack**, in the order they arrived. The band shows at
   most a host-set number of rows and says how many more there are.
5. **The chrome is configurable, not replaceable.** A person, an extension or the agent may set
   every Tier 1 element's options (show or hide, order, segments, a pane's side and width)
   through config keys (`[ui.<element>]`) and through
   [decision 0088](0088-one-call-places-a-surface.md)'s calls. Only the host declares Tier 1
   elements, and `input`, `consent` and `trust` take no content from anyone else: nothing reads
   keystrokes meant for the prompt, and nothing can fake a permission prompt.
6. **Invariant 12** now reads: the host declares the layout and every Tier 1 element; anyone may
   configure them and place Tier 2 surfaces in the host's placements, each labelled with who
   placed it; `input`, `consent` and `trust` are the host's alone.

## Consequences

- `orrery-proto`: the placements; `layout` gains its pane regions and `dock` its band rows.
- `orrery-cli`'s View keeps placed surfaces per session, labelled with their owner.
- Every client draws panes and the band, with fixtures. The mockups are drawn ahead of the build
  (plan 41).
- Drawbacks:
  - A pane takes width from the thread, and at narrow widths it must fold away.
  - A third-party client that has not added the new shapes shows no panes and no band. It is
    not refused, because its manifest stays valid. Its author is told by the conformance
    fixtures, not at install.
  - Labels are the only defence against a pane that imitates something else; the three
    elements that matter most (`input`, `consent`, `trust`) cannot be imitated in place.

## Open questions

- A pane's width (25% of the screen, its content's width, or resized by the person), how it
  folds at narrow widths, and the keys that move focus into it. Settled by a design pass before
  plan 41's client wave.
