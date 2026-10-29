# 0021 · The Orrery Cloud landing is the existing LandingDraft design

**Status.** accepted, settled with the user on 2026-10-19
**Date.** 2026-10-19
**Amends.** [0020](0020-two-products-two-sites.md) §2 and §3, and its Consequences (`Site-05` Cloud home).

## Context

Decision 0020 planned to rework `landing/next/` into a new Cloud page and drew it as `Site-05`. The
owner pointed out that the canvas already holds the Cloud landing: the `LandingDraft-*` artboards
(home desktop and phone, changelog, 404, social card), on the "Landing · DRAFT" page.

## Decision

1. **The Cloud product's landing is the `LandingDraft-*` design**, kept as drawn. `Site-05` is
   removed from `design/` and the canvas.
2. **Built later, it serves at `orrery.kouji.dev/cloud/`** (0020 §2 stands for where it lives and
   where sign-in goes).
3. **Every site page on the canvas is a fluid page:** 100% width in the canvas's fill mode, at phone
   and desktop sizes. Its nav and in-page links move between the artboards in Play.

## Consequences

- `LandingDraft-*` gains a fluid root and full-width containers. Its Docs link points to the Orrery
  docs (`Site-02`).
- When the Cloud page is built, `landing/next/` follows `LandingDraft-01`.

## Open questions

None.
