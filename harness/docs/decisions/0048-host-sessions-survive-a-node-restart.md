# 0048 · A host session survives a node restart, hibernated

**Status.** accepted — decided by the user on 2026-10-13 (readiness entry 169)
**Date.** 2026-10-13
**Amends.** decision [0044](0044-node.md) (what `node down` leaves), decision [0046](0046-sessions-in-containers-changes-git-permissions.md) §8 (the heartbeat's states), platform decision [0009](../../../docs/decisions/0009-session-limits.md) §3 (the retention sweep covers host sessions)

## Context

The upgrade drill (`scripts/stack/drill.py`, readiness entry 169) found that
`orrery node down`, a crash, a reboot or an upgrade ended every **host**
session on the machine: the next `node up` started with an empty table, and
the cloud dropped their rows on the next heartbeat. A **container** session
already survived the same restart, and survived idle: hibernated, listed,
the next message resumes it. The session store had everything needed to
carry a host session on (`orrery --resume <id>`, decision 0028); only the
node forgot that it held it.

## Decision

1. **The node writes its host sessions down.** `orrery node run` keeps
   `~/.orrery/node/host-sessions.json`: per session its id, the kernel's
   session id, its workspace (and the worktree the node made, with its
   repository and branch), the agent, the model as the node named it, the
   session store's directory, when it started, when it last did anything,
   whether a run ever started in it, and when it hibernated. The file is
   rewritten whole (through a temporary file) on every session start and end,
   at every run's start and end, on every wake, and at shutdown — so a crash
   recovers from the last write, not only a clean `down`. `serve` keeps none.
2. **A restart brings them back hibernated.** On start, every row comes back
   on the node's table **after** the node's fresh first session (still the
   default a bare `attach` lands on), without a kernel: listed `hibernated` by
   `sessions.list`, `node status` and the heartbeat. A row without a
   hibernation time (the last node crashed) hibernated at the restart. Not
   brought back: a session where nothing ran on no repository (the same rule
   `--continue` reads, decision 0028 §3; the new node opens a fresh one
   anyway), and one whose workspace is gone.
3. **The first attach or message resumes it.** The kernel is opened with
   `--resume <kernel id>` on the hub its clients already hold; the session's
   turns are published from its store first (decision 0006: a late joiner
   sees the transcript), then `orrery.session.setup {phase: "resumed"}`,
   then whatever runs next. It takes its own row on the table again; its runs
   ended `closed` at the `down` (decision 0028) and carry on from there.
4. **`hibernated` is a session state on the wire.** `sessions.list`, the
   heartbeat and the cloud carry it (`idle`, `running`, `waiting`, `done`,
   `failed`, `hibernated`); a container session reports it too while its
   container is stopped. The cloud stores and shows it ("hibernated · the
   next message resumes it"), not as lost.
5. **Retention applies.** A hibernated host session is swept by the same rule
   as a container session (`node.retain_days`, decision 0009 §3): removed
   past it when nothing is unpushed (its worktree goes unless
   `node.keep_workspace`), flagged when work is unpushed, announced two days
   before. A session in the node's own workspace holds nothing the sweep
   could lose; ending it removes no files.

## Consequences

- `NodeSession` gains `status` (what a listing says when the hub cannot);
  `Session::open_on` opens a kernel into an existing hub.
- Cloud migration `0008_session_hibernated` widens `machine_sessions.state`;
  an older cloud refuses a heartbeat that says `hibernated`, so the cloud is
  upgraded before nodes (the order `docs/operations.md` already gives).
- A resumed session talks to the node's provider as configured now; the
  model in its row is for listings.
- No invariant moves: the session store is read through the harness's own
  resume path, policy is the layers' as they are now (decision 0045 §5).

## Open questions

- Host sessions do not hibernate when idle (a host kernel is cheap); only a
  restart hibernates them.
