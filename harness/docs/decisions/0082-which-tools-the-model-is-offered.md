# 0082 · Which tools the model is offered: hide and show, a selector, core's tool search

**Status.** accepted · 2026-10-25 (the user, in session); amended 2026-11-06: §2 and §3 by
[0118](0118-finding-tools-on-demand.md)
**Date.** 2026-10-25
**Amends.** [plan 04](../plans/04-tool-registry.md) (the visible set can be narrowed per session,
and offered through a selector)

## Context

The model is told every tool in its visible set:
- tools that exist;
- intersected with the scope's globs;
- with what policy would not deny;
- from live extensions only.

The visible set is computed in `orrery-tools/src/visible.rs` and sits in the cached prefix of
every request.

An extension can add and remove its own tools for as long as its process lives
(`ext/register`), but cannot narrow what this session's model is told. Nothing offers a tool
without declaring it, so many tools — a few MCP servers' worth — cost every prompt their
descriptions.

## Decision

1. **`tools.hide {tools}` and `tools.show {tools}`** narrow the visible set for this session.
   - An extension lifts only its own hides.
   - Nothing shows a tool the visible set excludes (invariant 8: a role never widens the step's
     grant).
2. **How the visible set is offered is a part**, with a core default and an override:
   - **default:** declare every visible tool, as today;
   - **override:** `[tools] selector = "<name>"`. The selector returns which tools are
     `declared` and which are only `searchable`. Both are subsets of the visible set; the kernel
     drops anything else.
3. **Core's `tools.search`** finds searchable tools within the caller's visible set. A call to a
   searchable tool must follow a search that found it, in the same turn.
4. **The offer changes at turn boundaries only**, never mid-pass, so the cached prefix changes at
   most once per turn.

## Consequences

- `wire.rs`: `tools/hide`, `tools/show`; the hook `tools/select` (kind `selector`).
- `orrery-tools`: the per-session hides, and core's `tools.search`.
- `context-api.json` (decision 0073): `tools.hide`, `tools.show`, `tools.select` (host).
- **Cost:** none by default. A selector costs one round trip per turn. Deferred tools shrink every
  prompt.

## Open questions

None.
