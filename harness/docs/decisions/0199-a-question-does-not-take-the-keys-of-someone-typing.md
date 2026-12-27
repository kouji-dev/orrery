# 0199 · A question does not take the keys of someone who is typing

**Status.** accepted · 2026-12-27 (the user, in session: "I accept those")
**Date.** 2026-12-27
**Amends.** the keys of the consent bar as built by [plan 37](../plans/37-consent-flow.md): it is no longer modal while a message is being typed

## Context

The consent bar took the keyboard the moment it appeared. Someone in the middle of `and` allowed every such command for
the session with its `a`, and the other letters were lost. The web chat's card pulled the focus out of the message box.

## Decision

1. While the message or a list's search holds text, keys go where they went. Tab gives the question the keys, once it has
   been on screen for half a second; Shift+Tab gives them back.
2. While it is empty, the question has the keys half a second after it appeared, after the last key that went elsewhere,
   or after the question before it was closed.
3. A letter that is no answer goes to the message.
4. Esc and Ctrl+C deny and stop as before ([0005](0005-reasoning-folded-and-instant-stop.md)), also while someone types and over
   the list of commands. An open overlay or a scrolled thread still takes the first Esc.
5. Every client that answers with single keys follows this. One that answers by click only has nothing to do.

## Consequences

- One more key, Tab, to answer while a message is half written.
- A key pressed in the first half second goes to the message, in sight, instead of answering.
- The first letter of a message begun at an open question still answers it.

## Open questions

- Settled with the acceptance: `a` and `d`, which hold for the session, stay one key press. A second would cost a key each
  time to close one rare case.
- The time to answer runs while someone types (bucket item `Fmy4x8q1bpj`).
