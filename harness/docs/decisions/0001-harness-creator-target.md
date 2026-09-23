# 0001 · Orrery is a harness creator; the loop's flow is user-definable

**Status.** accepted
**Date.** 2026-09-23
**Amends.** `architecture.md` §1 (objective 1), §4.6 ("Can the user override it?"), §7

## Context

The spec already aims at composition: objective 1 is "make the harness itself
composable", and §7 splits every aspect into what the kernel fixes and what the
user fills. But it draws the line at the loop: §4.6 says "the shape is ours,
and deliberately narrow", and §7 closes on "we fix the shape and the decision
point, never the content". A user can change everything that runs *inside*
the loop, and nothing about the loop itself.

The product target, as the user stated it: Orrery provides an abstract
**harness creator** and a harness that is **fully customizable at every
level** — even the harness's own flow may differ, depending on what the user
wants to do — and a harness a user creates integrates into the `orrery` CLI.

## Decision

1. **Orrery is a harness creator.** The product is the means to build and run
   *your own* agent harness. The built-in harness is the default assembly,
   built from the same parts anyone else gets.
2. **Every level is customizable, the loop's flow included.** Which stages run,
   in which order, with which exits, is the user's to define. The kernel no
   longer owns the loop's shape.
3. **A user's harness is first-class in the `orrery` CLI** — installed,
   selected and run the same way as the built-in one.
4. **What stays fixed is the boundary, not the flow.** The invariants in
   [`../vision.md`](../vision.md) §4 hold for every harness, a user's included:
   policy-issued capability tokens, audit, dependency direction, bounded loops,
   memory visibility, the extension API rule.

## Consequences

- The kernel loop (`orrery-kernel`, `turn.rs`) must become **describable and
  replaceable**, not only interceptable. Today it is one hard-coded pass.
- "Every loop terminates" (invariant 6) moves from a property of our loop to a
  requirement the kernel **checks** on any flow: a termination predicate and a
  hard cap, enforced by the kernel.
- The CLI needs a notion of **which harness** a session runs, alongside which
  model and which profile.
- A user's flow must still emit the same AG-UI events and write the same
  session tree, so every client draws it and replay and attach keep working.
- The spec's §4.6 and §7 are amended, not rewritten: they describe the default
  harness from now on.

## Open questions

- **Q1** — how the flow becomes user-definable: a declared graph, a loop
  provided by an extension, or hooks at every phase.
  ([`../vision.md`](../vision.md) §6)
- **Q2** — what "a harness" is as a thing you install and select.
