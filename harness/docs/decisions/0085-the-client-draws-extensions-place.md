# 0085 · The client draws; an extension places and never draws

**Status.** accepted · 2026-10-31 (the user, in session)
**Date.** 2026-10-31
**Amends.** `architecture.md` §6.3 (custom renderers ship with the extension); decision
[0039](0039-extensions-provide-elements.md) §1–§3 (who draws an element an extension provides)

## Context

- The host declares the UI as one document ([decision 0002](0002-declarative-ui-tree.md)); a
  client draws it ([decision 0037](0037-a-client-is-an-extension.md)). ratatui and Ink each draw
  their own terminal output.
- `architecture.md` §6.3 let an extension ship its own drawing code per client (the `renderers`
  contribution, a `render` grant). Nothing uses it: the manifest accepts `renderers`, the host
  only names it.
- Decision 0039 lets any extension provide an element. Only a client that lists it in `draws`
  can draw it.
- The open-UI discussion asked whether an extension that shows UI is a second client, and
  whether an element's props differ from one client to another.

## Decision

1. **The host declares what and where; the client draws how.** An element's props are defined
   once, by whoever declares the element (the core, or an extension in `[[provides.elements]]`),
   and are the same for every client. A client chooses how an element looks, never what its
   props are.
2. **One client draws a screen.** An extension that shows something is never a client. What it
   sends is drawn by the client in use, with that client's elements. Several clients attached to
   one session (`orrery serve`) each draw the same document.
3. **No extension drawing code.** The `renderers` contribution and the `render` grant of
   `architecture.md` §6.3 are withdrawn. An element provided by an extension that is not a
   client is data (a props schema, a fixture, an optional fallback): drawn natively only by a
   client that lists it in `draws`, otherwise through
   [decision 0086](0086-tier-2-fallback-then-text.md)'s fallback order.
4. **Customisations are props.** Whatever a person or an extension customises is a prop of an
   element, never an option of one client. A session opened in another client draws the same
   document, so no session ever needs migrating between clients.

## Consequences

- `renderers` stays accepted in a manifest and unused, with a load note saying so, so no valid
  manifest stops being valid (invariant 10). The docs say an extension never draws.
- Every first-party client (ratatui, Ink, the ADE, `@orrery/chat`) draws every element the core
  declares, as before (decision 0042).
- Drawbacks:
  - A rich element an extension provides shows natively only on the clients that implement it;
    elsewhere it shows its fallback or its text form.
  - An extension cannot add an interaction no element offers; it asks for a new element instead.
- Ruled out: per-client widgets shipped by an extension (terminal components, or client modules
  the extension ships for each client).

## Open questions

- If a client-specific prop is ever allowed, sessions would need migrating between clients.
  Noted as the escape hatch; not designed.
