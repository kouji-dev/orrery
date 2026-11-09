# 0127 · A secret in a surface: a `TextField` marked secret goes only to the extension that asked

**Status.** accepted · 2026-11-08 (the user, in session: "do it now", choosing the design below) · its first open question settled by [0129](0129-setup-flows-keep-the-secret-field.md)
**Date.** 2026-11-08
**Amends.** decision [0123](0123-our-catalog-in-a2ui-format.md) (`TextField` takes a secret mark in our
extension slot); decision [0122](0122-a2ui-is-the-ui-format.md) §5 (a press on a surface holding a
secret is routed to its owner only). Answers the deferred item of [plan 50](../plans/50-a2ui-surfaces-and-mods.md).

## Context

A2UI v1.0 has no secret field. `TextField` with `variant: obscured` hides what is typed on the screen,
but nothing else: the typed text is laid over the data model for binding, a press resolves it into
its `context`, and the host may hand that context to its own events (`prompt.send`, `prompt.stage`,
`notify`, `state.*`) or, for the agent's surfaces, to the model. Asking for a key or a token through
a surface could therefore put it in a prompt, on the screen or in the workspace's kept state. Until
now only the host's own setup flows asked for secrets, through the surface library's `Form`, whose
secret field no client echoes.

## Decision

1. **The mark.** A `TextField` is secret when it carries `metadata.extensions.dev_getorrery.secret:
   true`, A2UI's own extension slot, so the message still passes A2UI's schema. The binder draws it
   as `obscured` whatever its `variant` says, and its text form is `•••` once anything is typed.
2. **The client keeps it.** What is typed into a secret field stays in the client's own view state,
   as typing already does: never in the shared data model, never in a patch, never stored. It leaves
   the client only inside a press's resolved `context`.
3. **Only to the owner.** A press on a surface that holds a secret field goes to the extension that
   owns the surface (`ui/a2ui` `action`) and nowhere else. The host refuses to run its own events
   from such a surface, naming why: a secret never becomes a prompt, a notice or kept state.
4. **Who may ask.** A surface with a secret field needs an owner that can receive it: a process
   extension. A mod (a JSON file, no process) holding one is refused at load, and so is the agent's
   `ui.show` holding one (its presses reach the model).
5. **Nothing records it.** The host does not log, audit or store a press's context. That stays true;
   with a secret it is a rule, not a habit.

## Consequences

- `orrery-proto`'s bound `textfield` gains `secret`; `orrery-bind` reads the mark; ratatui, Ink and
  `@getorrery/chat` draw it masked; the host's routing and the mod loader enforce §3 and §4.
- An extension that asks for a key builds one secret `TextField` and a `Button` whose action names an
  event of its own; it receives the key in that action's `context` and stores it where it keeps
  credentials. Docs: `extend/catalog.md`, `extend/components.md`.
- The surface library's `Form` stays: the host's setup flows still use it. Moving them to a secret
  `TextField` changes what a script and an already released client send to answer them, so it waits
  for its own decision.

## Open questions

- Moving the setup flows (providers' keys) from `Form` to a secret `TextField`, and how scripts and
  released clients answer them meanwhile.
- A secret typed in one attached client is not visible to another; a person who switches client
  mid-way types it again.
