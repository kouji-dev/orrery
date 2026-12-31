# Run 27 · Allow answers only a permission

One item, `Fmy5o6z64jt`.

## Problem

Allow in Needs you promises one thing (decision 0173): yes, this once. The app must only offer it for a prompt where
that is what the key does.

**Done means:** Allow and Deny show for a tool the launcher names, and for nothing else.

## Decision

The launcher names the tools whose prompt its keys answer, and one more hook tells the node which tool is asking. The
node, not the window, decides; it keeps no answer for anything it was not told about. Decision 0216, proposed, amends
point 6 of 0173.

| Option | Score of 30 | Why not |
|---|---|---|
| The window reads the words of the prompt | 18 | words change, and state never comes from words here (0173) |
| **The hook names the tool, the node holds the list** | 26 | taken |
| Answer through the hook's own reply, no key typed | 19 | the hook would have to wait for the person; worth its own try later |
| No Allow for Claude Code | 30 | the best score and it removes what 0173 was accepted for: it is the way back |

## Design

- **Launcher:** a hook on `PermissionRequest`, in the background, runs `orrery node asking --tools <names>`. It prints
  nothing and always ends with 0, so it decides nothing for Claude Code.
- **Node:** `terminal.asking { terminal, tool, answerable }`. What was asked last is kept as one of: not known, a listed
  tool, another tool. A permission is answerable only over a listed tool. Another tool holds until the person has typed
  and then it finishes, a new prompt is sent or the turn ends. `asking` never changes a session's state.
- **Window:** the buttons need the ask's `tool`. One condition.
- A hook that is missing, late, off or older leaves the row without buttons. A hook that is lost leaves the tool named before it standing.

## The list

`Bash`, `PowerShell`, `Edit`, `Write`, `NotebookEdit`, `WebFetch`. Claude Code's page on permissions gives a plain "Yes"
as a tool's first choice. **Which key picks it is still observed, not documented, and was not tried again in this run:** a
real Claude Code costs money. That is for the review.

## What a person notices

A plan, a question, a tool of an MCP server or one not on the list: no buttons, a press opens the session. A machine
whose Orrery is older shows none until it is updated.

## Way back

Take `answers` out of Claude Code's `orrery.toml`: no buttons, and nothing else changes.

## Reviews

Two agents that did not write it: one for security, one for quality and speed.

| Found | Done |
|---|---|
| An unlisted prompt ended when any agent finished a tool of that name, or its turn | it ends only after the person has typed |
| After a refused plan the whole next turn had no buttons | the next prompt sent ends it |
| A finished tool's JSON over 64 KiB lost its name | 1 MiB, for both commands |
| "Several" did the same as a tool with no name | taken out |
| Docs: several listed tools, `may_be_asking`, limits of the command | written |

Left as it is: with agents working in parallel, a tool that finishes takes the buttons away (the careful side). Claude
Code's `PostToolUseFailure` hook is not used: whether it also fires after Esc is not documented well enough, and the
session would then read as working for ever.

## Tests and trial

The one test pass: 632 tests of the parts it touches, one failure. That test still ended a plan with nobody typing; it
now holds both halves of the new rule.

In the real window, with two made-up agents that run the same hooks as Claude Code's launcher: the command's row had
Deny and Allow, the plan's had none. Allow typed `1` into the command's session, and no key reached the plan's.

Speed, whole process, debug build, a hook's JSON of 200 KB: `asking` 87 to 112 ms, `notify --stdin` 95 to 133 ms, and
89 to 105 ms with a small one. `asking` runs in the background, so no prompt waits for it.

## Together

A fresh agent read the change as one and ran the suites: 2,385 tests pass, and one of the two flaky ones of
`sidebar_sections.rs` failed once in six runs. It found one more order in which a key for another prompt counted as an
answer; fixed, with its test. Three sentences of the docs were corrected.

## What to look at in the review

- **Not tried with a real Claude Code** (it costs money): that `1` is "yes, this once" for each of the six tools, and that
  the hook runs in the background. A minute by hand: one command, one edit, one plan.
- **Decision 0216** is proposed, not accepted.
- With agents working in parallel in one session, rows often have no buttons.
