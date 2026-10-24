# 0070 · Each model has its own context window

**Status.** accepted · 2026-10-23 (the user, in session)
**Amends.** [decision 0019](0019-real-cost-and-resume-on-exit.md) (prices per model: windows follow the same
shape); the footer's context meter ([decision 0007](0007-design-elements-are-the-contract.md))

## Context

A provider declared one `max_context` for every model it serves, and both the context assembler
(where the kernel elides or compacts) and the footer's meter were capped by it. Anthropic declared
200K, so Claude Haiku 5.5, Sonnet 5.5 and Opus 5.5 — 1M-token models — compacted at 200K and the
footer read five times too high (33% after two messages). A provider extension already lists
per-model windows (`WindowSheet`), but nothing read it before the cap.

## Decision

1. **One window per model, from the most specific source, first found wins:**
   1. **Configuration:** `[windows."<model>"] tokens = N` (an exact id, or a `prefix*`), in any
      layer, the same shape as `[prices."<model>"]`. Writing it by hand is the whole setup
      ([decision 0003](0003-config-is-the-setup.md)).
   2. **The window the provider runs the model at:** its `context_window` hook (Ollama loads a
      model at its `contextLength`, not at the model's maximum).
   3. **The provider, live:** what its model listing reports for that id (Anthropic's Models API
      `max_input_tokens`), kept from the last listing the session saw. A provider reports the
      window *its requests get*, never more: Anthropic caps the listing by its declared sheet,
      because it sends no long-context beta (Sonnet 4 / 4.5 are 200K without one, 1M with it).
   4. **The provider extension's declared sheet** (`WindowSheet`).
   5. **The provider's `max_context`**, only for a model none of the above names.
2. **The kernel and the footer use the same window.** The context assembler budgets each pass
   against the model in use's window; the footer's percentage is the last prompt against it. A model
   switch (`/model`) switches the window with it.
3. `max_context` is no longer a ceiling over listed windows: it is the fallback for an unknown model.
4. **A model with two sizes counts at the size requests get.** Over-reporting is the failure that
   matters — a pass budgeted at 1M against a 200K request is refused instead of compacted — so a
   live maximum never outranks what the provider actually asks for.

## Consequences

- A session on a 1M model now runs to about 1M before it compacts. Longer prompts cost more (Claude
  Haiku 5.5 bills a prompt above 100K at its long rate); `[windows."<model>"] tokens = 200000`
  compacts earlier on purpose.
- `config explain windows."<model>".tokens` names where a window came from.
