# 0086 · Tier 2 fallback: native, then the sender's fallback, then text

**Status.** accepted · 2026-10-31 (the user, in session); §2 amendment proposed by [0122](0122-a2ui-is-the-ui-format.md) (the fallback rides in A2UI's component metadata)
**Date.** 2026-10-31
**Amends.** `architecture.md` §6.2 ("a mandatory core-only fallback", "must be informative");
decision [0039](0039-extensions-provide-elements.md) §2 (the host sends the fallback); settles
the open question of decision [0042](0042-required-elements-no-fallback.md)

## Context

- A `custom` surface must carry a fallback (`orrery-proto` `SurfaceKind::Custom.fallback`,
  `architecture.md` §6.2).
- Decision 0039 §2 had the host send each client either the element or its fallback. Decision
  0042 left Tier 2 fallback undecided, and nothing sends one.
- The design's `custom` element already draws, when it has no fallback, its props as
  `key value` lines (`clients/cells` `CustomView`, `clients/cells-ts` `custom`).
- The model never reads a surface. It reads a tool result's `value`; the surface goes to
  clients.

## Decision

1. **The order.** A Tier 2 node a client cannot draw natively is drawn as the fallback its
   sender stored with it, or else as its text form.
2. **The fallback is optional.** A sender may attach one, made of core elements only, checked
   when it is sent (refused, naming the id that is not core). It is stored with the node: in the
   UI document, and in the session for a tool result or a placed surface. An old session still
   draws after its extension is gone. `[[provides.elements]] fallback` is the default a sender
   gets when it gives none.
3. **The text form is global.** It is a function of the node and the same in every client: core
   kinds by the rules of `render_text` (`clients/json`), anything else as its props, one
   `key value` line each. It is not stored. Fixtures check that every client draws it alike.
4. **The client resolves.** One document serves every attached client, so the node carries its
   fallback and each client picks what it can draw. The host never sends a different document
   to different clients.
5. **Where nothing draws, the text form is used:** `orrery run -p`, `--json` (beside the node),
   `session/read`, and stock AG-UI clients ([decision 0072](0072-stock-ag-ui-clients-work.md)).
6. **Tier 1 is unchanged:** required, with no fallback (decision 0042).

## Consequences

- `orrery-proto`: `Custom.fallback` becomes optional. Additive: every surface that parsed before
  still parses.
- §6.2's "the fallback must be informative" becomes a recommendation; `--json` still carries the
  fallback when there is one.
- Every client draws the order, with conformance fixtures for each step.
- Drawbacks:
  - The text form is plain. A sender that cares how its element degrades gives a fallback.
  - It saves the model nothing: the model reads `value`. The saving is for clients without the
    element and for whoever reads the session.

## Open questions

None.
