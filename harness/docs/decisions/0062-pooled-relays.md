# 0062 · Pooled relays: a registry in presence, a client carried between replicas

**Status.** accepted, from platform decision [0015](../../../docs/decisions/0015-a-pooled-cluster-later.md) §6 ("a registry mapping machine to relay pod"), as platform [plan 13](../../../docs/plans/13-pooled-cluster.md) built it
**Date.** 2026-10-18
**Amends.** decision [0045](0045-relay-and-the-ws-wire.md) §3 (two internal routes) and §4 (presence names the replica)

## Context

Decision 0045's relay kept one in-memory machine map: a client reached its
node only on the replica the node dialled. Behind any ingress, two replicas
mean a coin toss.

## Decision

1. **Opt-in per replica.** `--internal-url` (`RELAY_INTERNAL_URL`) makes a
   replica part of a pool; `--relay-id` (`RELAY_ID`, default the URL) names
   it; `--peer-secret` (`RELAY_PEER_SECRET`, default `RELAY_TOKEN`) signs what
   replicas send each other. Without `--internal-url` nothing changes: no
   lookup, `/internal/*` refused.
2. **Presence is the registry.** `/relay/presence` carries `relay_id`,
   `internal_url` and `at` (the relay's unix ms). The latest replica to say
   online holds the machine; an offline from a replica that no longer holds
   it, or an older `at` from the same one, is ignored. The answer's
   `replaced` names the previous holder, which the new one tells to close its
   socket (`POST /internal/disconnect`, signed): a half-open socket does not
   hold clients until the idle timeout.
3. **A client is admitted where it lands, and carried.** The replica checks
   the token and stamps the `Hello` (0045 §5, 0058) as before; when the node
   is not here it asks `/relay/locate` (cached 5 s) and opens
   `GET /internal/client/<machine>[/<session>]` on the holder, signed
   `X-Orrery-Peer: <unix s>.<HMAC-SHA256>` over the machine, the session and
   the account (`X-Orrery-Account`), within 60 s. Frames pass both ways
   unchanged; the holder's close frame (a revoke's `4401`, a limit) reaches
   the client. A holder that refuses is "machine offline", and the cached
   answer is dropped.
4. **The control plane sends to the holder.** A hint goes to the replica
   holding the machine, then the Service. A machine's revoke goes to its
   holder (its carried clients close with it); a token's or an account's goes
   to every replica holding a machine and the Service.

## Consequences

- Cloud migration `0016_relay_presence` (`relay_id`, `relay_url`,
  `relay_seq` on `machines`); route `POST /relay/locate`.
- The Helm chart runs `relay.replicas` > 1; each replica's internal URL is
  its pod IP.
- Per-session limits are counted on the holder, across replicas.

## Open questions

- A token revoke reaches a replica that holds no machine only through its
  periodic re-check (`RELAY_REVERIFY_SECS`).
- `/internal/*` is served on the public listener too (signed, not hidden); a
  second, private listener if that is ever not enough.
- IPv6 pod IPs need brackets in `RELAY_INTERNAL_URL`.
