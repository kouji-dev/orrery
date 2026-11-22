# 0096 · Ink is first-party and moves with ratatui

**Status.** superseded by [0141](0141-one-client-on-native-shell.md); Ink retired by [0154](0154-ink-is-retired.md). Was accepted · 2026-11-01 (the user, in session). Amended by [0101](0101-the-ade-and-the-chat-manage-extensions-as-the-harness-does.md): `@getorrery/chat` moves with them on extensions and tools.
**Date.** 2026-11-01
**Amends.** nothing. It settles the open question of decision
[0091](0091-ui-ground-rules.md) (whether Ink stays held to the full catalog).

## Context

- Decision 0091 kept Ink first-party "for now" and left plan 42 to measure the cost.
- Plan 42 built the whole catalog `orrery/1` in Ink: about 1,500 lines beside ratatui's drawer,
  matching ratatui's snapshots frame for frame at 80 and 40 columns and without colour.

## Decision

1. **Ink stays a first-party client, held to the whole catalog** (0091 rule 7).
2. **ratatui and Ink move together.** A change to what ratatui draws, its keys or its states lands
   in Ink in the same change, and the other way round. Neither ships ahead of the other.
3. **The proof is the snapshots.** Ink's catalog test (`clients/ink/test/catalog.test.tsx`) draws
   every catalog fixture and props state and compares it with ratatui's snapshots; a difference
   fails the change.

## Consequences

- Every TUI change costs two implementations, Rust and TypeScript, and a parity run.
- Binding stays one implementation ([decision 0095](0095-one-binder-in-rust.md)): only drawing is
  doubled.
- `CLAUDE.md` carries the rule for every change.
- Drawbacks:
  - Slower TUI work: nothing lands in one terminal client alone.
  - A frame Ink cannot draw the same way (a terminal image protocol, a style Ink lacks) needs an
    agreed difference written in both clients' Limits, not a silent drift.
