# 0028 · Quitting is not cancelling: resume continues what was cut off

**Status.** accepted — settled with the user on 2026-09-27
**Date.** 2026-09-27
**Amends.** decision [0005](0005-reasoning-folded-and-instant-stop.md) §4 (Ctrl+D); decision [0011](0011-agent-tree-bounded-and-resumable.md) §3–4 as built; plan 25's `--continue`

## Context

The user quit while an agent was working, came back, and nothing
continued. Three faults, each enough on its own:

1. **Ctrl+D records a cancel.** It cancels the run and waits for it to
   settle, so the log holds `run.stop: cancelled`. Resume continues only a
   run with no stop, so it sees nothing to do.
2. **A person's attached agent has no run in the log.** The run 0022 §2
   opens for `/code-reviewer …` or `/agents create …` bypasses the path that
   writes `run.start` / `run.stop`: resume cannot see it.
3. **`--continue` takes the newest session, even an empty one.** A bare
   `orrery` creates one at once, so `--continue` after it lands on nothing.

## Decision

1. **Quit records `closed`.** Leaving the process (Ctrl+D, `/quit`, the
   terminal closing, the serve process stopping) stops the work the same
   way, but the run's stop is `closed`, not `cancelled`. Resume treats
   `closed` as cut off and continues it, agents and all (0011 §4). Esc and
   an explicit cancel stay `cancelled`: the person chose to stop, and resume
   does not undo that.
2. **Every run is recorded.** A run opened for an attached task goes
   through the same path as any run, with `run.start`, `run.stop` and the
   agent entries.
3. **`--continue` skips empty sessions.** A session with no turn is not a
   candidate; `--resume <id>` still opens it by name.

## Consequences

- `RunStop` gains `Closed`; the log's `run.stop` accepts `closed`.
- Both modes are tested on the real binary: interactive (quit mid-agent,
  `--continue`, the agent carries on) and non-interactive (`run -p` killed
  mid-run, `--continue`).

## Open questions

None.
