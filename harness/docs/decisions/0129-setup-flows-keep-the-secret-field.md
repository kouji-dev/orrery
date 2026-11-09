# 0129 · The setup flows keep their `Secret` field

**Status.** accepted · 2026-11-08 (the user, in session: "Keep the Secret field")
**Date.** 2026-11-08
**Settles.** decision [0127](0127-a-secret-in-a-surface.md)'s first open question.

## Context

Decision 0127 marks a secret `TextField` inside an A2UI surface. It left open whether the host's own setup flows
(a provider's key) should move from the surface library's `Form` field `FieldKind::Secret` onto that marked
`TextField`. The `Secret` field is already drawn masked in ratatui, Ink and `@getorrery/chat`, never echoed, logged
or stored. Scripts and released clients answer it as it is.

## Decision

1. The setup flows keep `FieldKind::Secret`. A key is hidden there today in every client; moving it changes nothing a
   person sees.
2. There are two ways to ask for a secret, each for its owner: the host's flows use `Secret`; an extension's surface
   uses a `TextField` marked secret (0127).

## Consequences

- Nothing to build. Scripts and released clients keep answering setup flows unchanged.
- Two code paths mask a secret, one per kind of asker. A client that draws one must draw the other (both are in the
  conformance fixtures and each client's tests).

## Open questions

- None from 0127's first question. Its second (a secret typed in one client is not seen by another) stays open.
