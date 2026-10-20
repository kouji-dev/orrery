# 0064 · The bridge carries a pod's outbox and the node's extensions

**Status.** accepted, from the gaps decision [0063](0063-the-node-runs-sessions-through-the-runner.md) left open, as platform [plan 13](../../../docs/plans/13-pooled-cluster.md) and [plan 12](../../../docs/plans/12-sessions-in-cloud-and-handoff.md) found them
**Date.** 2026-10-18
**Amends.** decision [0063](0063-the-node-runs-sessions-through-the-runner.md) §2 (a pod's log reaches Cloud at hibernation) and its open questions 2 and 3; decision [0046](0046-sessions-in-containers-changes-git-permissions.md) §3 (a Docker container gets nothing of `~/.orrery` but its configuration)

## Context

As of 2026-10-18:

- A pod session's store is on its volume. The node copied it out at each
  hibernation and replicated the copy, so Cloud saw the log only then. The
  copy carried no outbox numbering (the node wrote that into the copy), so the
  next hibernation's copy replaced it, and the rows were numbered again in
  another order than Cloud already held.
- An extension installed or removed on the node never reached a container
  session: a Docker container got no extensions at all, and a pod got the
  cache's hash from when the node started.
- Decision 0063's third open question (no change set from a claimed pod) was
  the probe: `orrery attach --json` with nothing submitted ends at the first
  run it is shown, replayed too, so on a session that had run a turn it left
  before the file moved. A pod's `serve` publishes its changes after a turn,
  and the bridge carries them (`node_sessions::runner_tests`
  `a_pod_sessions_changes_reach_the_nodes_clients_through_the_bridge`; a live
  `GET /events` on a `serve` after a turn shows them).

## Decision

1. **The bridge has requests of its own.** A container's `serve` answers
   `bridge.*` requests from the connection presenting its bridge secret
   (`ORRERY_BRIDGE_SECRET`) only; any other connection is refused, naming
   that. Nothing in them is beyond what the agent, as the same user, can do to
   its own files.
2. **`bridge.outbox` drives a pod's outbox.** The calls the replication makes
   on a local store (`prepare`, `set_epoch`, `ack`, `resend_from`, `fork`,
   `gone`) are made on the pod's own `sessions.db` while its `serve` is up, so
   its log reaches Cloud turn by turn and every copy of the store carries its
   numbering. Hibernated with its volume, the session waits for its next
   `serve`; once a snapshot let the volume go, the node's copy
   (`container-state/<id>`) is the store, and the next pod starts from it.
   A Docker session is unchanged: its store is on the node already.
3. **`bridge.extensions` brings the node's extensions in.** Docker sessions
   get the extension cache too (`<node dir>/extension-cache`, read-only at
   `/opt/orrery-ext`), as pods do (decision 0063 §2). The node watches what is
   installed and its user configuration; on a change it fills the cache under
   the new hash and sends each running `serve` the hash and its configuration
   rendered again (decision 0046 §3's rules). The `serve` relinks
   `~/.orrery/extensions` and writes the file; its tools poll reloads them
   (decision 0060 §5). A session not running gets them at its next start.

## Consequences

- `orrery-transport`: `BridgeOps`, `Sessions::with_bridge_ops`,
  `BRIDGE_PREFIX`. `orrery-cli`: `serve::InnerBridge`,
  `cloud_sync::{Via, apply}`, `Containers::extensions_loop`.
- `ORRERY_NODE_EXT_SECS` sets how often the node looks (default 3 s).

## Open questions

- A key the new configuration names that the running `serve` was not started
  with resolves at its next start.
- An ended pod session whose snapshot never reached Cloud loses that tail.
