# 0007 · The design's elements are the UI contract, cell for cell

**Status.** accepted — §2 and §6 amended by [0043](0043-animations-on-the-wire.md) (the mark is an animation definition sent over AG-UI, drawn by one component per language)
**Date.** 2026-09-25
**Amends.** [0002](0002-declarative-ui-tree.md) (the vocabulary, how a client draws a node), [0004](0004-prompt-dock-and-caret.md) (the caret), [0005](0005-reasoning-folded-and-instant-stop.md) (the fold line)

## Context

`design/harness/Orrery Harness.html` now designs every UI component of a
harness in a terminal: 63 elements (List 1: the 11 chrome elements and the
16 content kinds; List 2: 36 more — pickers, panels, notices, setup
screens), each in every state (default, focused, loading, empty, error,
disabled, plus variants), at 80 and 40 columns, in colour and in mono, and
9 whole screens. It fixes the cell grid, the palette, the glyphs and the
region order.

Decision 0002 said *which* nodes exist and left *how* each is drawn to the
client. That is how the clients drifted: ratatui and Ink each invented a
banner, a footer, a tool line. A design this exact is only useful if every
client reproduces it, and "reproduces" has to be checkable.

## Decision

1. **The design is the contract, and it is executable.** The design's own
   renderer runs headless (`clients/conformance/design/generate.mjs`) and
   writes every element-state and screen as goldens: each row's text and
   the classes on each cell. A terminal client passes when it reproduces
   them **cell by cell** — text and paint; in mono, what is painted (ink,
   weight, reverse, underline), not class names. Where the sample itself is
   wrong (it drops a word, a count is a constant), the client does the
   right thing and the place is listed in `design/deviations.json` with
   its reason; the test fails on an unlisted difference and on a listed
   one that no longer differs.
2. **One drawing per language, shared by every client in it.**
   `clients/cells` (`orrery-cells`, Rust) and `clients/cells-ts`
   (`@orrery/cells`) hold every element as a pure function from a **view
   model** (serde / JSON, the same field names in both) and a width to rows
   of classed runs. A client maps classes to styles through a theme —
   `graphite` (truecolor), `paper`, `ansi-16`, `mono` — and never decides
   what goes in a cell. The props under `conformance/design/props/` are the
   view models' executable schema.
3. **One definition per shape.** Before an element got its own function it
   was checked against the others; where two draw the same shape they share
   one definition:

   | Shared definition | Used by |
   | --- | --- |
   | the **input** box (`input`) | input, vim indicator (its `vim` prop), steering (its `steer` label), the prompt under the slash, mention, toast and attachment elements |
   | transcript **blocks** (`user`, `prose`, `tool`, `res`, `outcome`, `fold`, `steer`, `queued`, `alert`, `done`) | thread, message/turn, stack/section, tool card, steering, every screen |
   | the **overlay** box (`ov`) | palette, help, rewind, models, resume, OAuth, MCP, skills |
   | the **dock panel** head (`panel_head`) | todos, subagents, background processes |
   | the **footer** | footer, context meter, permission mode, status line (empty) |
   | the **notice** row | context meter (warn / compacting / failed) |
   | **table** (drop priority, flex, left-trim) | table, cost, markdown tables |
   | **task** rows | task, pinned todos |
   | **diff** lines | diff; edit approval is the diff node with per-hunk decisions |
   | the **bar** | progress, context meter, skills install, update, retry |

   Kept apart, because their shape differs: slash vs @-mention completion,
   message/turn selection vs the action row, consent vs question, plan card
   vs question.
4. **On the wire, a design element is a node.** `NodeKind` gains
   `Element { el, props }`: a design element by id, its props the view
   model. Tier 2 elements (plan, context grid, cost, models, resume, session
   tree, MCP, skills, welcome, compaction, todos, subagents, background …)
   may be emitted by the host or an extension. **Tier 1 elements** — consent,
   trust, toast, retry, update, exit summary, notification, permission mode,
   and the chrome nodes themselves — only by the host; `check_contributed`
   refuses an extension's `Element` naming one, so the chrome still cannot
   be faked (invariant 12). An unknown `el` is a loud error in debug and the
   custom element's fallback in release.
5. **Regions.** `layout(fullscreen)` orders banner (the thread's first
   item) → thread → **overlay** → dock → consent → input → footer. The
   `overlay` is a new Tier 1 container: an element in it draws its own box
   over the foot of the thread, and the thread dims under it. The dock keeps
   pinned panels (todos, subagents, background) when no flow is asking,
   and notices (toast, retry, compaction progress) on its top row.
6. **Facts the host adds.** Banner: harness, branch, provider, state, error.
   Status: tokens in/out. Footer: permission mode, tokens, cost, model (and
   whether it is reachable), context used/limit, status-line slots. Turn
   metadata: how long, how many tools, tokens and cost — what the outcome
   line prints. Every prop is optional and additive (invariant 10).
7. **Client view state stays the client's.** Scroll position, the list
   cursor, what is typed, which fold is open, the search query, vim mode,
   the chosen theme's preview — never sent to the host. What the client
   *does* comes back as intents on the node (`select`, `press`, `toggle`,
   `submit`), as before.
8. **The caret is the terminal's cursor.** Where the design draws the caret
   block, a terminal client places its hardware cursor as a blinking block
   there (IME input needs the real cursor), and paints nothing itself.

## Consequences

- `orrery-proto::ui` gains `Element`, `Overlay`, and the optional props
  above; typegen regenerates `@orrery/protocol`.
- `orrery-cells` + `@orrery/cells` are the drawing; `ratatui` and `ink`
  paint their rows. The old per-client widgets that drew the same things
  differently are removed as each element moves over.
- Conformance gains the design goldens (63 elements, 412 states, 9 screens)
  and runs them in Rust and TS.
- Elements whose backing feature does not exist yet (checkpoints for
  rewind, permission modes beyond default, plan mode, background
  processes, a file index for `@`, edit review) are drawn, fixtured and
  keyed now; the host declares them once the feature lands. Nothing about
  the element changes when it does.

## Open questions

- Whether `paper` and `ansi-16` are picked automatically from the
  terminal (COLORFGBG, `TERM`), or only by `ui.theme`.
- The exit summary is printed after the alternate screen closes; whether a
  client that never took the alternate screen prints it at all.
