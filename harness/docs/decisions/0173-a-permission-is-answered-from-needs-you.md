# 0173 · A permission is answered from Needs you

**Status.** accepted · 2026-12-07 (the user, asked in session which of the old ADE's last features to build, chose:
"Answer from Needs you", described as: Allow or Deny a permission from the Needs-you list and from a notification,
for CLIs that accept an answer (Claude Code); others keep "answer in the conversation")
**Date.** 2026-12-07
**Amends.** decision [0151](0151-view-calls-and-agent-state.md) §6 to §8 (what a hook may report, and Claude Code's
hooks) and decision [0148](0148-every-agent-cli-comes-from-an-extension.md) §5 (one more field of a launcher).

## Context

- The old ADE let a person approve or refuse an agent's permission request from its queue, without opening the
  agent. The desktop app's Needs you listed who waits and said "answer in the conversation".
- A session's state comes from its CLI: a bell, OSC, or the CLI's hooks reporting with `orrery node notify` (0151).
  `needs-you` said that it waits, never what for.
- The agents are other people's CLIs. Their own prompt is on the terminal's screen and takes keys; none documents a
  way for another process to answer it.

## Decision

1. **A hook may say what the wait is:** `orrery node notify --state needs-you --ask permission`, with the prompt's
   words as `--text` or from the hook's own JSON (`--stdin` reads its `message`). The node keeps it as the
   terminal's `ask { id, kind, text }` while that needs-you holds, and sends it with the state.
2. **A launcher declares the keys its CLI's prompt takes:** `answers = { permission = { allow, deny } }` in
   `[[provides.launchers]]`. No `answers`: nothing changes for that CLI.
3. **Needs you offers Allow and Deny** on a session whose `ask` is a permission and whose launcher declares the
   keys, with the prompt's words on the row. Every other row is as before: a press opens the session.
4. **The answer is typed by the node, only into that question:** `terminal.answer { terminal, ask, input }` writes
   the keys only while the terminal's `ask` is still that one; otherwise it refuses ("the question is gone") and
   nothing is typed. An answer is an input: the needs-you ends.
5. **The CLI's own prompt stays** on the terminal's screen and still takes its keys there.
6. **Claude Code is the first:** its `Notification` hook reports `permission_prompt` as a permission; its keys are
   `1` to allow and Esc to deny.
7. **A notification says what is asked** (the prompt's words in its body). Pressing it opens the session, as before.

## Consequences

- The keys are the CLI's own, observed and not documented: a CLI's new version can change them, and then Allow or
  Deny types the wrong thing into its prompt. The launcher's manifest is where they are corrected.
- Only "allow once" and "deny": a prompt's other choices (always allow, a comment) are answered in the conversation.
- Allow from the list is given without the terminal in view: the row shows only the hook's one line, not the
  command's whole text. The person who needs it opens the session.
- A CLI with no hook for its permission prompt (a bell, OSC) cannot say what it asks: its rows keep "answer in the
  conversation".
- The desktop app only: the terminal ADE has no Needs you list.
- No button on the system's notification: nsh's notifications carry none.

## Open questions

- Questions with choices (Claude Code's `elicitation_dialog`): `ask` has room for another kind; none is defined.
- The same for Codex, Copilot, Cursor and Pi: each needs a hook that says "permission" and its keys.
