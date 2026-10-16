# 0056 · `workspace.read` reads the base side too

**Status.** accepted
**Date.** 2026-10-16
**Amends.** decision [0051](0051-the-persons-workspace-actions.md) (adds one optional field to `workspace.read`)

## Context

A session's live changes (`orrery.session.changes`) carry paths and line
counts against git's index, not lines. A client sees a file's diff only when
the transcript holds one (an edit tool's diff surface). A file a command or a
write wrote, or any file of a session re-attached after a node restart, had
none, so Cloud showed "+1" and no content. The ADE reads both sides from the
local disk, which a browser far from the machine cannot do.

## Decision

`workspace.read` takes an optional `base: true`. With it, the node answers
with the file as git's index holds it (`git show :./<path>`, relative to the
workspace), the side the live changes are measured against. A file the
index does not hold is refused with `not_found`, which a client reads as
"new file". Every other rule of `workspace.read` holds: inside the workspace
only, 1 MiB, text only, the person's action (no consent), audited.

A client draws a changed file's diff as `base` → disk. Cloud does so for a
file whose transcript holds no diff, through the relay.

## Consequences

- Absent or `false`, `base` changes nothing: old clients and nodes agree.
- An old node ignores `base` and answers with the disk; the client then shows
  no change rather than a wrong one.

## Open questions

- The ADE could use the same for a remote session's review, instead of
  "the session runs on another machine".
