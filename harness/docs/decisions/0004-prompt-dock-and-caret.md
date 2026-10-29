# 0004 · Prompts dock above the input; the input shows a caret, a label and a hint

**Status.** accepted
**Date.** 2026-09-24
**Amends.** [0002](0002-declarative-ui-tree.md) (the fullscreen layout's regions; the `input` node)

## Context

Under decision 0002 the fullscreen layout is banner, thread, input, footer.
A host flow's question, form or list was drawn **inside the thread**, as part
of the live turn, while the answer was typed in the input box at the bottom —
two places, with nothing but the placeholder tying them together. Setting a
Gemini key showed a form row far above and `> type the value…` below, with no
caret: ratatui hid the terminal cursor on every frame, and nothing drew one.

## Decision

1. **A dock region.** The fullscreen layout gains a `dock` node between the
   thread and the input. While a flow asks something, its active question,
   form or list is drawn in the dock, directly above the input, under a
   header saying what is being set up and which step it is. Once answered,
   it collapses to one `✓` line in the thread.
2. **The input says what it wants.** The `input` node gains `label` (drawn
   inside the box before the value, e.g. `Gemini API key ›`) and `hint`
   (a line under the box: what to type or paste and what the keys do).
3. **A caret.** Every client shows where typing goes: ratatui places the
   terminal cursor in the input (a blinking bar), Ink draws one.

## Consequences

- Tier 1 grows by one node (`dock`); it is the host's, like the rest of the
  chrome (invariant 12). Conformance gains a fixture for it.
- The consent bar keeps its place above the input; the dock sits above it.

## Open questions

- Whether a long form should page inside the dock or scroll.
