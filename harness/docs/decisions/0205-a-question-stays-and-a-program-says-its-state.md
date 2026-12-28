# 0205 · A question stays until it is answered, and a program says its own state

**Status.** proposed · 2026-12-28
**Date.** 2026-12-28
**Amends.** [0151](0151-view-calls-and-agent-state.md) §5 to §8 (where a terminal's state comes from, and Claude Code's hooks);
[0173](0173-a-permission-is-answered-from-needs-you.md) §1 and §4 (when an ask ends); [0148](0148-every-agent-cli-comes-from-an-extension.md) §5 (one more field of a launcher)

## Context

Several agents run side by side, and the person reads their dots. With a real Claude Code, a sub-agent that ended a tool cleared Needs you while the main
agent's permission prompt was still on the screen, and Esc or an API error left the session on working. Orrery's own agent never said that it works or asks.
Other agents print a status record, [OSC 7501](https://www.superlogical.com/rex/docs/build/program-status) (a proposal, revision 0.4), which nothing read.

## Decision

1. **A question holds until an answer, `done` or the end of the process.** A `working` or a failed reply beside it (another agent's) leaves it. Allow and Deny go then, because the
   question may have been answered elsewhere; a second permission beside an open one gets none either. Keys that only move (arrows, Home, End, paging, Tab)
   answer nothing, but Allow and Deny go: the choice may have moved. An Allow is typed once.
2. **The order of the sources:** the CLI's hooks, then its status record, then OSC 9;4, 9, 777 and the bell. After a first record the last group is ignored,
   until `clear` or a shell's prompt mark (`133;A`).
3. **The record is read on the `osc` route.** `blocked` is a question, `error` needs you, `idle` and `clear` are running. A record with an `id` (a part of the
   program) is ignored. Its words are shown after `It says:`. Its question ends with its next record or Ctrl+C. **It never offers Allow:** only `orrery node notify` says that something is a permission.
4. **`orrery node notify --state failed`:** a reply failed, so it needs you and asks nothing. Claude Code's `StopFailure` hook runs it.
5. **Esc or Ctrl+C ends `working` for a CLI read through hooks.** Claude Code's `Interrupt` hook is exact, but a version before 2.1.335 does not know it and stops
   every start with a warning.
6. **A launcher names variables of its CLI:** `env = { PI_PROGRAM_STATUS = "1" }`, never `PATH` nor `ORRERY_*`.
7. **Orrery's terminal client sends the record,** and rings when it asks while its window is away.

## Consequences

- The app draws the node's state alone: it no longer reads the bell or typing itself. A notification comes for each new question, at most every
  10 seconds for one agent that still waits.
- Tests: `orrery-node/src/terminal/signals.rs`, `orrery-node/tests/terminals.rs`, `clients/ratatui/tests/status_record.rs`, `clients/app/src/notify.rs`.

**Limits.**
- Allow goes as soon as another tool of that agent ends. The conversation still answers.
- A hook sent just before Esc can land after it: the session says working until the next report.
- Esc that only closes a menu shows running until the next tool.
- Claude Code asks the terminal before it sends the record and Orrery does not answer, so it stays on its hooks.
- A program killed while it asked stays in Needs you until Ctrl+C, in a shell that marks no prompt (OSC 133).
- A letter typed beside a prompt that stays open ends its question, as before; a permission right after it gets an Allow.
- Text printed by any program can fake a state, or silence that terminal's bell. It cannot give an Allow.

## To go back

Take `record` out of `Signals::osc` and the pi launcher's `env` line: the bell and OSC 9 count as before.
