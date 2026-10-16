# 0057 · `workspace.read` says which side it read

**Status.** accepted
**Date.** 2026-10-17
**Amends.** decision [0056](0056-workspace-read-reads-the-base.md) (adds one optional field to the reply)

## Context

Decision 0056 accepted that an old node ignores `base` and answers with the
disk, expecting the client to "show no change rather than a wrong one". In
practice that is a wrong answer: a session on a node built before 0056 drew
every changed file in Cloud with no red or green line at all, while the live
changes beside it said `+33 −33`. Nothing told the person why, so it read as
a broken diff, not an old node.

## Decision

The reply to `workspace.read` (`WorkspaceFile`) carries `base: true` when it
is the index side. A node that answers a `base` request without it is older
than 0056: the client refuses that read with what to do ("the orrery node on
this machine is too old to read a file's staged side; update orrery there
and restart its node") instead of diffing the disk against itself.

## Consequences

- Absent or `false`, `base` in the reply changes nothing for a client that
  never asks for the index side.
- Cloud shows the refusal where the diff would be; the file list and its
  counts stay as they are.
- Supersedes 0056's consequence "the client then shows no change".
