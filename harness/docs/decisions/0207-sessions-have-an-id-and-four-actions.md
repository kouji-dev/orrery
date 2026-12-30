# 0207 · A session has an id, and four actions

**Status.** proposed
**Date.** 2026-12-30
**Amends.** 0164 §9 (the keys of `[[sessions]]`), 0145 §3 (a saved session may be started by an action), and 0186's consequence that only a view's commands are actions

## Context
A session was known by its name, which a rename breaks, or by its terminal id, which dies with the terminal.
`orrery command` opens files and pages but cannot see, start, show or name a session.

## Decision
- A `[[sessions]]` row has an `id`. The app writes it once for a row that has none; a person may write their own.
  A name is only shown; every action, call or stored thing that points at a session uses the id.
- The app owns four exposed actions: `orrery.session.list`, `open`, `focus` and `rename`. They answer and take ids.
- The host checks the input and asks the desktop shell, which alone knows what is open and what has the keys.
- No action asks the person (0188 §5 holds). `focus` does not take the keys from someone typing. A caller's rename
  says who did it, with Undo.
- `open` starts a stopped session the person saved, with their program and folder. Nothing is typed into it.

## Consequences
- Every program in a session sees the names, states and folders of all sessions, and may rename or start them.
  `list` gives no directory, branch, machine, command or conversation id.
- An app older than this does not know `id` and refuses to start such a row: going back means removing the `id` lines.
- The shell still keys panes, `[[tabs]]` and terminals by name: ids are turned into names at the action's edge.
- Desktop only: sessions in folders exist nowhere else.

## Open questions
Whether a rename or a start of another session should ask first. `session.create` and `session.remove`.
