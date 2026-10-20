# 0001 · One runtime, many machines: node, relay, control plane

**Status.** accepted, settled with the user on 2026-10-11; §3 ("never holds provider keys") amended by [0007](0007-providers-configured-centrally.md); §3 ("or code") superseded by [0013](0013-cloud-keeps-every-session.md) and [0014](0014-a-session-moves-between-machines.md); §4 amended by [0016](0016-the-requester-answers.md)
**Date.** 2026-10-11
**Amends.** nothing in the platform docs. Extends the harness: `orrery serve` becomes the node
(harness plan 17), and harness plan 08 open item 1 (remote auth) is answered by
[`plans/01`](../plans/01-node.md) and [`plans/02`](../plans/02-relay.md).

## Context

The harness runs on one machine. `orrery serve` holds one session in the foreground, with no auth. Many
clients can watch it, and the first consent answer wins. The ADE runs external agents in terminals.
Users want the same agents running on their own PCs and on cloud machines, followed from any screen,
including the phone. Similar tools today cover one slice each: Happy (a phone remote for a local
agent), Coder Agents and OpenHands (self-hosted cloud agents), Kilo (cloud and mobile).

## Decision

1. **Every machine runs the same `orrery node`.** It is the harness runtime as a daemon, holding many
   sessions. There is no separate cloud runtime.
2. **Nodes dial out to a relay.** A machine is reachable without an inbound port. The relay joins
   clients to `(machine, session)` and stores nothing but routing.
3. **A control plane** holds accounts, the machine registry and presence, the provisioner, config sync
   and push. It never holds provider keys or code.
4. **One session, many clients.** Every attached client gets the same stream. Input and consent
   answers from any of them reach the session, and the first valid consent answer wins (harness
   decision 0041).
5. **The platform adds machines.** Cloud machines are created by the provisioner and enrolled like any
   other machine. Their workspace layer is the repo they were created from.
6. **The wire is the harness's.** The relay carries the existing frames unchanged, over WebSocket.

## Consequences

- `serve` grows into `orrery node`: many sessions, auth, daemon, interactive attach ([`plans/01`](../plans/01-node.md)).
- A new relay ([`plans/02`](../plans/02-relay.md)) and control plane ([`plans/03`](../plans/03-cloud.md)).
- `orrery-transport` gains a WebSocket listener. The TS SDK gains a pluggable transport.
- Rules out: a cloud-only runtime, inbound ports on user machines, and secrets in the control plane.

## Open questions

[`vision.md`](../vision.md) §6: end-to-end encryption, who runs cloud machines, concurrent prompts,
isolation, and team consent.
