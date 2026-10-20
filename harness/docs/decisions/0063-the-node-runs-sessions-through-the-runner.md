# 0063 · The node runs its sessions through the runner trait; a pod's serve watches itself; container sessions move

**Status.** accepted, from platform decision [0015](../../../docs/decisions/0015-a-pooled-cluster-later.md) §1, §3 and §4 and decision [0014](../../../docs/decisions/0014-a-session-moves-between-machines.md), as platform [plan 13](../../../docs/plans/13-pooled-cluster.md) and [plan 12](../../../docs/plans/12-sessions-in-cloud-and-handoff.md) step 3 built them
**Date.** 2026-10-18
**Amends.** decision [0046](0046-sessions-in-containers-changes-git-permissions.md) §1 (a third `node.sessions`), §3 (where a pod's `orrery` and state come from) and §6 (who watches a pod's workspace)

## Context

`orrery-runner` had a `SessionRunner` trait and a cluster runner, and `orrery
node` used neither: `node.sessions = "k8s"` was read and then ran every
session on the host, silently. A container session could not move (plan 12
step 3: "a container session does not move yet"), and `/handoff` typed in one
said "not on a joined node": the `serve` inside is not the joined node.

## Decision

1. **One trait, two runners, no fallback.** `node.sessions = "container"`
   (Docker) and `"k8s"` (a pod per session) both go through
   `orrery_runner::SessionRunner`. The cluster runner is the `k8s` feature of
   `orrery-cli`; the release build and the node image
   (`deploy/node.Dockerfile`, `ghcr.io/kouji-dev/orrery`) carry it. A build
   without it, or a cluster that does not answer, stops `node run` naming the
   fix. A node never runs on the host what was asked to run elsewhere.
2. **A pod is its own machine.** Its volume holds the workspace (`/work`,
   subPath `work`) and the `serve`'s state beside it (`/orrery-state`, subPath
   `state`), both made by the init step as the session user (git refuses a
   worktree another user owns). `orrery` comes from `node.k8s.orrery_image`; the node's fixture
   directories are copied in at each start (a pod mounts no host path); the
   package caches are a read-only volume (`node.k8s.package_cache`); the
   node's extensions are cached by the hash of what is installed
   (`node.k8s.extension_cache`, filled by the node at
   `node.k8s.extension_cache_dir`, linked in by the `serve` line). Hibernating
   copies the state out to `container-state/<id>`, which the node replicates
   to Cloud as it does a Docker session's.
3. **A pod's `serve` watches its own workspace** (no `ORRERY_NO_WATCH`): its
   `orrery.session.changes` reaches clients over the bridge, and the node
   watches nothing. The person's own workspace actions (decision 0051) are
   refused on a pod session ("no workspace on this node"), not done on a copy.
4. **Past `node.k8s.hibernate_hours`** a hibernated pod session is snapshotted:
   its workspace comes off the volume as a handoff bundle (`base..snapshot`,
   decision 0014 §3) placed in the node's own clone, its state into
   `container-state/<id>`, and the volume goes. The next message starts a
   fresh pod from them, resuming its `serve`.
5. **Container sessions move.** The node gives a move a container session
   stopped at its turn boundary: Docker's clone, or the pod's workspace
   copied out, and the `serve`'s store. A session landing on a container node
   becomes a clone of its own (a worktree's `.git` names a host path no
   container has) with no container until its next message. The source keeps
   no copy: the work travelled, and nobody edits a container's clone by hand.
6. **`/handoff` in a container session is the node's.** The command, the
   slash typed as a message and `session.handoff` are answered by the node,
   which asks Cloud for the move and says each step in the session until it
   is ready. With no machine named it lists the machines to name: the picker
   is a flow of the `serve` inside, which is not joined. The `handoff` grant
   is checked as for a host session.

## Consequences

- `SessionRunner` gains `snapshot(c, into)` (the workspace and state onto the
  node), `prune`, `reconcile` (the warm pool) and `due_for_snapshot`.
- `cmd::handoff::Host` gains `record`: a session held other than as a host
  session, stopped for the move.
- `container-state/<id>` goes when its session ends, once Cloud holds its log;
  the retention sweep takes what a crash left.

## Open questions

- The snapshot's bundle is placed on the node's own volume; uploading it to
  object storage needs a Cloud route that is not there yet.
- A pod session's log reaches Cloud at each hibernation, not turn by turn.
- On kind, no change set reached a client from a session pod: its `serve`
  watches `/work` and gets the events, but publishes nothing (in an unclaimed
  pod it does). §3 stands; the cause is open (plan 13).
