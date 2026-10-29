# 0047 · The platform run end to end: what the boundaries now agree on

**Status.** accepted
**Date.** 2026-10-13
**Amends.** decision [0041](0041-consent-as-built-and-who-answers.md) §3 (a node with nobody attached), decision [0044](0044-node.md) (an unknown session id; `restart`; `node status` exit code), decision [0045](0045-relay-and-the-ws-wire.md) §2–§4 (the client token checked before the upgrade; relay tickets; `machine` on the `HelloAck`), decision [0046](0046-sessions-in-containers-changes-git-permissions.md) §2, §3, §6, §8 (restart, setup history, `pushed`, the heartbeat), the `[permissions]` grammar (spec `05-policy`; the per-action keys)

## Context

The whole platform was run on one machine for the first time
(`scripts/stack`, [`docs/stack-walkthrough.md`](../../../docs/stack-walkthrough.md)):
the real `orrery-cloud`, `orrery-relay`, a node joined by device code, the
CLI signed in, two ratatui terminals through the relay, a container session
on the stand-in image, and the web app against the same stack. Each piece
had passed its own tests against mocks of the others; at the boundaries they
disagreed. This records how they agree now.

## Decision

1. **A node with nobody attached holds a consent prompt.** `HubPrompter`
   for the `node` holder no longer answers "nobody" when no client is
   attached: the prompt is published, the session reads `waiting`, the
   heartbeat says so at once (below) and the node asks the control plane to
   push "needs you"; whoever attaches next is replayed the open prompt and
   answers it. The policy's deadline still ends it (`TimedOut`). `serve` and
   `run` are unchanged (decision 0041 §3).
2. **A node refuses a session id it does not hold.** Only a single-session
   listener (`serve`, no factory) answers any id on its one session; a node
   with one session refuses an unknown id with `HelloAck.refused`, naming
   `sessions.list`.
3. **`HelloAck.machine`.** Every acknowledgement of a node (pipe, WebSocket,
   through the relay) names the machine the session runs on: the node's id on
   the account once joined, its host name before. Optional, additive.
4. **Heartbeat on change, notify when nobody watches.** A joined node looks
   at its sessions every second and heartbeats at once when a state or
   `needs_you` changes (otherwise every 30 s). Reports carry `repo` and
   `branch` beside `title`. When nobody is attached and a session starts to
   wait, or a run ends `done` / `failed`, the node calls `POST /node/notify`
   (the control plane pushes ids only, honouring `notify.*`).
5. **`restart` is implemented.** The control plane's queued `restart` is
   acknowledged, then the node stops as `node.stop` does and comes back: under
   systemd it exits 75 (`Restart=on-failure` restarts it); elsewhere it starts
   a detached copy of itself with the same arguments
   (`ORRERY_NODE_AFTER=<pid>`: the copy waits for its predecessor). The
   process's own job (`contain_self`) allows breakaway for that one child;
   nothing else leaves it.
6. **Setup history is kept.** Every `orrery.session.setup` event of a
   container session is appended to `~/.orrery/node/setup/<session>.jsonl`:
   republished into the hub when a restarted node restores the session, and
   served as the session's history past the ring (`ColdReplay`). Removed with
   the session.
7. **`orrery.session.changes` says what was pushed.** `SessionChanges` gains
   optional `pushed: {branch, pr_url?}`, set when the session's own
   `git.push` / `git.pr` result is `ok` (the node taps the hub; a tap is not
   a client and counts for nothing) and carried by every later event.
8. **The relay checks a named token before the upgrade.** A client token in
   `Authorization` or `?token=` is verified before the WebSocket opens: 401
   refused token, 403 a node token or a ticket for elsewhere, 503 machine
   offline, each body saying what to do. A token only in the `Hello` (a
   browser) is checked after, as before.
9. **Relay tickets.** `POST /api/v1/relay/ticket {machine_id, session_id?}`
   issues a client token that lasts 60 s and is bound to that machine (and
   session); `/relay/verify` reports `session_id`; the relay refuses it
   anywhere else; no API route accepts it. A browser attaches with a ticket
   instead of pairing itself as a client.
10. **Per-action permission keys.** `[permissions] shell | network | commit |
    push | pr = "allow" | "ask" | "deny"` is sugar for the lists
    (`tool(builtin.bash)`, `net(domain: *)`, `tool(git.commit)`,
    `tool(git.push)`, `tool(git.pr)`), read by the policy loader, the git
    policy and the floor's unnamed-verb check alike; the lists keep working
    and the two mix. An unknown action or value is a load error naming what is
    accepted. The control plane validates the same shape.
11. **Small contracts.** `orrery --version --json` prints one object;
    `orrery node status` exits 1 when no node runs (with `--json` it exits 0:
    its readers look at `running`); `orrery-relay healthcheck`.

## Consequences

- `orrery-transport`: `Hub::tap`, `HelloAck.machine`, `Sessions::find`
  refuses unknown ids on a node.
- `orrery-proto`: `Pushed`, `SessionChanges.pushed` (`harness/protocol`
  regenerated); clients keep `pushed` when they keep `changes`.
- `orrery-policy::actions`; `orrery-config` floor reads it.
- `orrery-broker::Containment::allow_breakaway`.
- The conformance stream `tool-call-consent.jsonl` calls `builtin.bash` (there
  is no `builtin.shell`).
- Rules out: a node denying consent because nobody happened to be attached; a
  browser holding a long-lived client token to attach.

## Open questions

- The TUI does not draw `HelloAck.machine` or `pushed` yet (the clients pass).
- A relayed `attach` still ends when the node goes away (decision 0046).
