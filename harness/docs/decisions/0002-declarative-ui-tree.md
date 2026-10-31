# 0002 · The UI is a declarative tree the host owns; fullscreen is the first layout

**Status.** accepted — §2 "every renderer must draw both" and §5 "Clients **must** implement every declared mode" amended by [0040](0040-choosing-a-client-and-what-it-must-draw.md) (required to run vs required for a capability); §2's core vocabulary grown by [0090](0090-chart-raster-and-image.md) (chart, raster, image); §5's fixed regions by [0087](0087-placements-panes-and-the-band.md) (panes and the band); §2 grown by [0092](0092-components-are-structures-bound-to-data.md) (the `component` node) and [0094](0094-the-catalog-orrery-1.md) (the catalog `orrery/1`)
**Date.** 2026-09-24
**Amends.** `architecture.md` §6.2 (vocabulary), §6.4 (who owns the screen), §6.7 (client-owned chrome); `plans/09-surfaces.md`, `plans/09b-client-ratatui.md`

## Context

Decision 0001 makes every level of a harness customizable. The UI is the
first level a user meets, and today it is only half abstract:

- **Content is abstract.** Turn content travels as AG-UI events and
  `orrery-proto` surfaces, and every client draws the same vocabulary.
- **Structure is not.** Each client invents its own chrome and the host never
  declares it: the banner, the input box, the footer and status line, the
  agent's state, the consent bar, the queued lines and the layout itself.
  The ratatui client computes "thinking / running / done" itself. The Ink
  client has no banner and no commands, and host flows reach only the
  in-process client.

A harness someone else builds cannot change what it cannot declare. And a
client that "does what it likes" makes the experience differ per client.

The user's requirement: the harness speaks to clients **only through AG-UI**.
Every part of the UI — layout, banner, thread, messages, input, footer, status
line, lists, buttons, questions — is a declarative node (`type` + `props`, with
actions that come back to the harness as intents). The host keeps the tree
**synchronized** to every registered client whenever a node changes. The
layout is declared and enforced (`layout: fullscreen` first). The thread is
virtualized so a long session never stutters or flickers.

Two lines in the spec stood in the way:

- **§6.2, "compose rather than extend".** Keep the vocabulary to about 12
  primitives and compose anything richer from them.
- **§6.4, "hybrid inline".** Settled turns go to the terminal's own
  scrollback, and the mouse is never captured, so selection and scrollback
  stay native. The spec's own table records the price of full-screen:
  "Text selection — Lost; Scrollback — Reimplemented".

## Decision

1. **One UI document per session, owned by the host.** It is a tree of nodes
   `{ id, type, props, children }`, published over AG-UI:
   - **`STATE_SNAPSHOT`** carries the whole document at `/ui` on attach and
     re-attach;
   - **`STATE_DELTA`** carries JSON Patch ops under `/ui/...` on every change.

   The harness never draws and never addresses a client directly. Clients
   render the document, and every interaction returns as an **intent**
   addressed to a node id and an action.
2. **The vocabulary has two tiers, and every renderer must draw both.**
   - **Tier 1 · structure**, declared **only by the host**: `layout`,
     `banner`, `thread`, `message`, `input`, `footer`, `status`. An
     extension cannot emit these, so it cannot fake the chrome.
   - **Tier 2 · content**, emitted by the host or extensions. This is today's
     surface library (text, table, tree, diff, progress, stream, task,
     question, form, stack, markdown, custom) plus `list` (navigable and
     selectable), `button`, `command` (a command line with its output and exit
     status) and `collapsible`. Text keeps its style modes.
   - `custom` stays, namespaced and with a mandatory core fallback.

   §6.2's "compose rather than extend" still holds for extensions. The core
   vocabulary grows here by decision, and only by a decision.
3. **The thread's items are the session's turns.** Turn content keeps flowing
   as AG-UI `TEXT_MESSAGE_*` and `TOOL_CALL_*` events and turn surfaces, so
   AG-UI compatibility and streaming are untouched. The `thread` node declares
   where they go. The host adds per-turn `message` metadata: role, the agent's
   state, echo and outcome.
4. **The agent's state is the host's.** The host computes and declares
   `thinking`, `executing`, `waiting`, `loading`, `done` and `error`, with
   their words. A client only draws them, as the design's state marks or as
   text.
5. **The layout is declared, and fullscreen is first.** `layout` has
   `mode: "fullscreen"` and ordered regions: banner, thread (with the input at
   its foot), footer.
   - Clients **must** implement every declared mode, and conformance enforces
     it.
   - How a client draws a region is its own; which regions exist and in what
     order is not.
   - Fullscreen means the client owns the whole screen (alternate screen) and
     scrolls the thread itself. Keys: PgUp, PgDn, Home, End. The mouse wheel
     is captured. Text selection moves to Shift+drag, the terminal's own
     bypass of mouse capture.
   - The spec's price for fullscreen is accepted, knowingly: selection by
     Shift+drag, and scrollback reimplemented as the virtualized thread.
6. **The thread is virtualized by contract.** A client renders a window of
   the thread (about 50 items plus overscan), keeps top padding so the
   scrollbar and position stay stable, sticks to the bottom while following,
   and never redraws what did not change. The host sends the whole thread; the
   window is the client's.
7. **Consent stays host-minted.** Consent and trust prompts are Tier 1
   interactions that only the policy engine and host can put up (§6.2's rule
   and invariant 2 are unchanged). An extension's `question` is attributed to
   the extension, as before.

## Consequences

- **`orrery-proto`** gains a `ui` module (node types, actions, patch paths).
  Typegen regenerates `@orrery/protocol`.
- **`orrery-agui`** emits `STATE_SNAPSHOT` for `/ui` (never emitted today) and
  `STATE_DELTA` under `/ui`.
- **`orrery-client`**'s store keeps the UI document beside the turns, and
  `sdk-ts` mirrors it.
- **The host** (`orrery-cli`) owns a `View` that builds and diffs the document:
  - the banner becomes a Tier 1 node, replacing the `orrery.banner` custom;
  - the input node carries the placeholder, mode and command specs;
  - the footer and status carry state, model, workspace and usage.
- **The ratatui client** becomes a fullscreen document renderer. The inline
  viewport, `insert_before` scrollback and client-computed status go away.
- **Ink and json** implement the same document: Ink at parity, json as
  pass-through.
- **Conformance** gains UI-document fixtures (snapshot, deltas, re-attach,
  every Tier 1 node, every new Tier 2 kind). A client failing one is not a
  client.
- **Gaps this closes:** `STATE_SNAPSHOT` finally emitted; host flows reaching
  every client, not only the linked one; a command path for Ink.

## Open questions

- **Inline layout.** Should `layout: inline` return as a second declared mode
  for people who want native scrollback? Not now; fullscreen first.
- **Leaving fullscreen.** On exit, print the transcript (or a summary and a
  resume hint) to the normal screen, so a finished session is not lost with
  the alternate screen?
- **Theming.** How far a client may restyle a Tier 1 node. The rule for
  surfaces (`plans/09-surfaces.md`) is the starting point.
- **Consent in production.** The engine runs `ConsentMode::Never` today, so
  an ask becomes a deny. Turning prompts on is its own decision.
