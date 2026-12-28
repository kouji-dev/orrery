# 0204 · A report outlives the call that waited for it

**Status.** proposed · 2026-12-28
**Date.** 2026-12-28
**Amends.** [0021](0021-the-agents-extension.md) §2 (attached agents); [0011](0011-agent-tree-bounded-and-resumable.md) (a message wakes a parked agent)

## Context

An attached agent's report goes to the call that waits for it (0014 §3, 0021). A tool call ends after 5 minutes (0032 §3), and the agent goes on: its report
was kept for a wait that no longer existed. And a message to an agent someone had stopped was logged as delivered and lost.

## Decision

1. **When the last wait on an agent ends without its report, the agent is its producer's again**, as a background agent is (0032 §1). A busy producer is told
   that it goes on, once per run of the agent. The other agents that call started and never waited for go the same way. Nobody is told of an agent stopped
   together with its wait, or after Esc.
2. **Only the person continues an agent that was stopped**, by writing to that agent: a router's redirect does not count. An agent's or an extension's message is refused with who stopped it. A message continues one
   that ran out of turns or failed, and its report says so.
3. **A fork ends at its creator's last row with no tool call left open**, and numbers its rows on from there. A summary made before the fork counts for it.

## Consequences

- A typed `/reviewer` that takes ten minutes fails its call, then wakes the main agent with the report.
- A stored fork numbered from 1 is read in the order of its ancestry; its parent's summary does not count for it.
- Tests: `orrery-harness/tests/fire_and_forget.rs`, `tests/reports.rs`, `orrery-session/src/conformance.rs` (`a_fork_reads_its_parent_then_itself`).

## To go back

Remove the guard in `TreeFacade::join` (`orrery-harness/src/build.rs`) and `may_continue` (`orrery-agents/src/lib.rs`). The numbering can stay.
