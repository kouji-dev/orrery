# 0036 · A quit with main idle closes the tree; a crash after a completed run is continued too

**Status.** proposed
**Date.** 2026-09-30
**Amends.** decision [0028](0028-quit-is-not-cancel.md) §1 (as built by plan 35 A9)

## Context

Decision [0032](0032-sub-agents-fire-and-forget.md) lets agents outlive the
run that spawned them: main answers and its run ends `completed` while its
agents work on. 0028 §1 continues only a run with no stop or one stopped
`closed`, so quitting in that state (or a crash, or `run -p` killed while it
waits for its agents) left `--continue` with nothing to do.

## Decision

1. **A quit with main idle closes the tree.** With no run in flight but
   agents of the last run working, and only after a run that ended
   `completed` (a stop someone chose took its agents), closing writes a
   second `run.stop` of that run, `closed`, detail `main was idle; its agents
   were working`, before anything is stopped.
2. **A log that ends with a `completed` run's agents working was cut off by a
   crash.** With no quit recorded, `resume::plan` reads it the same way.
3. **Both are continued with main idle.** The agents that were working are
   put back around it; their reports start main's next run (0032 §1). Those
   that cannot be restarted are recorded `stopped · interrupted`, and main is
   woken at once, led by `sub-N interrupted · not restarted`.
4. Agents are read from the tree (from the latest `run.start` at which no
   agent worked), not from the last run alone.

## Consequences

- `resume::TREE_CLOSED`, `Recorder::close_tree`, `ResumePlan.outlived`,
  `Harness::continue_agents` (plan 35 A9).
- Tested in both modes: pipe and `run -p --json` in `orrery-cli/tests/resume.rs`;
  ratatui through ConPTY (`LOG.md`, 2026-09-30).

## Open questions

- Whether §3's immediate wake of main is wanted when nothing was restarted
  and nothing reported.
