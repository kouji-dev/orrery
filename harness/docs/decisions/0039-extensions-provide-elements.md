# 0039 · Extensions provide elements; a client that cannot draw one falls back

**Status.** accepted — settled with the user on 2026-09-30; §5 amended by [0040](0040-choosing-a-client-and-what-it-must-draw.md) (install refuses only what a client needs to run); for Tier 1, §2 and §5 by [0042](0042-required-elements-no-fallback.md) (no fallback, refused); §1–§3 by [0085](0085-the-client-draws-extensions-place.md) (no extension drawing code); §2 for Tier 2 by [0086](0086-tier-2-fallback-then-text.md) (the client resolves the fallback, then the text form)
**Date.** 2026-09-30
**Amends.** decision [0007](0007-design-elements-are-the-contract.md) §Tier 2 elements (who may add one, how a client learns it); `architecture.md` §6.3 (custom renderers per client); plan 27's "not built: a UI-element registry"

## Context

Decision 0007 makes the design's elements the UI contract and lets the host or
an extension emit Tier 2 elements, but only the built-in set exists: an
extension's own component travels as a surface. With clients as extensions
(0037), "X provides the terminal components" needs elements to be a
contribution of their own.

## Decision

1. **`[provides] elements`** — an extension declares an element: an id, a
   props schema, a conformance fixture, and a **fallback** built from the
   core set (nodes and elements every client draws).
2. **A client declares what it draws** at attach (`client/attach`, 0038): the
   element ids it implements. The host sends an element to a client that draws
   it, and its fallback to one that does not; nothing is ever dropped.
3. **A client extension provides drawing for elements** the same way — its
   `clients` entry lists element ids it implements beyond the core set, and its
   package carries the fixtures that prove them.
4. **Chrome stays the host's.** An element may not name a Tier 1 id
   (invariant 12): the host refuses it at registration.
5. **Conformance is the gate.** A package that declares an element or claims to
   draw one ships fixtures; `orrery install` runs them and refuses a client that
   fails a core element.

## Consequences

- Plan 27's "UI-element registry" is built as part of plan 36.
- The layout, order, keys and states of an element are the declaring
  extension's, and the fixtures are the contract every client meets.

## Open questions

- Whether an element can be shadowed by a client's own (default: no; a client
  draws the declared one or the fallback).
