# 0216 · Allow answers only a named tool

**Status.** proposed
**Date.** 2026-12-31
**Amends.** 0173 point 6 (which of Claude Code's prompts Needs you answers)

## Context
Decision 0173 says Allow means "allow once". Claude Code tells the tool it asks for through its `PermissionRequest` hook.

## Decision
1. **A launcher names the tools whose prompt its keys answer:** its CLI's hook runs `orrery node asking --tools <names>`
   before the prompt. The command prints nothing and exits 0, so it decides nothing for the CLI.
2. **The node decides, not the window.** `terminal.asking { terminal, tool, answerable }` records what was asked. A
   needs-you is a `permission`, with `tool`, only over a listed tool; anything else is a `question`.
3. **Nothing known is no button.** No hook, unreadable JSON, and an unlisted tool give no Allow or Deny. An unlisted one holds until
   the person has typed in the terminal, and then its tool finishes, a new prompt is sent or the turn is done.
4. **`asking` never changes a session's state.**
5. **Claude Code's list:** `Bash`, `PowerShell`, `Edit`, `Write`, `NotebookEdit`, `WebFetch`, told by a
   `PermissionRequest` hook in the background. Its keys stay as in 0173.

## Consequences
- Plans, questions, MCP tools and every other tool are answered in the conversation.
- A third-party launcher with `answers` gets no buttons until it adds the `asking` hook.
- A machine or an extension without `asking` shows no buttons.
- The list is kept by hand: a new tool needs a try and a release.
- With agents working in parallel, a tool that finishes takes the buttons of another one's prompt away.
- A sandboxed command's network request names no tool, so it has no record of its own.
- The keys are still typed, and observed rather than documented.
- A hook that is lost leaves the tool named before it standing.
- One more short process for each permission request.

## Open questions
Answering through the hook's own decision, with no key typed.
