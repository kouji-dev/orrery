# 0083 · Asking and telling the person: ask kinds, notify, status, keys

**Status.** accepted · 2026-10-25 (the user, in session)
**Date.** 2026-10-25
**Amends.** [decision 0023](0023-an-agent-creates-agents.md) (`person.ask` takes kinds)

## Context

- **Asking is narrow.** `person.ask` takes a question and an optional list of choices, from Rust
  only.
- **Telling is impossible.** An extension cannot raise a notice or show a status. Toast, notify
  and the status line are Tier 1 elements only the host declares (invariant 12, decision 0042).
- **Keys cannot be bound.** An extension has no way to bind a key.

Some harnesses let extensions draw their own terminal components. That cannot happen here: the host declares
the UI (decision 0002), and the terminal is a client's (decision 0037 §7).

## Decision

1. **`person.ask` takes a `kind`.** With no kind, it behaves as today.

   | Kind | Asks |
   |---|---|
   | `choose {choices, many}` | one choice, or several |
   | `confirm {detail}` | yes or no |
   | `text {placeholder, multiline}` | a line, or several |
   | `form {fields}` | several fields at once, drawn as the `form` surface |

   The answer is a string, or JSON for `many` and `form`. A run that cannot ask refuses, saying
   why (as decision 0023's ask does).
2. **`ui.notify {level, text}`** asks the host to show its own toast (`info`, `warn`, `error`),
   labelled with the extension. With no screen it goes to stderr and the json stream.
3. **`ui.status {key, text}`** sets one segment of the host's status line, labelled with the
   extension: latest only, and cleared by sending no text.
4. **Keys are data.**
   - **Declared:** `[[provides.keys]] key = "…", command = "…"`. A key runs a command, and a
     command is a tool call (decision 0020).
   - **Overridable** in config (`[keys]`, decision 0003).
   - **Reserved:** Esc, ^C, ^D, Enter and Tab are the host's, and a manifest that binds one is
     refused at install, naming the key.
5. **No custom terminal components.** An extension draws through surfaces, Tier 2 elements and
   the calls above.

## Consequences

- `wire.rs`: `PersonAskParams.kind`; `ui/notify`, `ui/status`.
- `manifest.rs`: `[[provides.keys]]`.
- **Every client draws** the new ask kinds, notices and status segments — ratatui, Ink, the ADE,
  cloud web — with conformance fixtures (decision 0042), and the mockups change with them.
- `context-api.json` (decision 0073): `person.ask` (kinds), `ui.notify`, `ui.status`.

## Open questions

None.
