# 02 · Relay

## Target

A self-hostable relay that joins any client to any session on any enrolled machine. Nodes reach it by
dialing out. It keeps nothing but routing, and if end-to-end encryption is settled
([`vision.md`](../vision.md) §6.1), it cannot read what it routes.

## Today

Nothing. The frames it will carry already exist (`orrery-transport`: `Hello`/`HelloAck`, AG-UI frames,
`Request`).

## New

- A WebSocket listener, `orrery-transport/src/listener/ws.rs`, so browsers can use it too.
- A new crate, `harness/core/crates/orrery-relay`, built as one binary.
- `orrery node join <relay>`, with device-code pairing.

## Work

- [x] WebSocket listener: one frame per message, unchanged
- [x] Relay: routes `client ↔ (machine, session)`; one outbound socket per node, multiplexing its sessions
- [x] Node side: dial out, reconnect with backoff, report presence (online, offline; "busy" is the cloud's `needs`, from `/node/notify`)
- [x] Pairing: `node join` shows a device code; the control plane approves it ([`plans/03`](03-cloud.md))
- [x] Settle E2E (platform decision); if yes, a Noise channel between the client device key and the node key — settled "not for now" by [decision 0008](../decisions/0008-sign-in-network-relay.md)
- [x] Self-host packaging: one binary, one config file, TLS through a reverse proxy or built in — the binary, the config file, `cloud/deploy/relay/` (image, compose with Caddy on 443, service unit, runbook), and built-in TLS: `orrery-relay` tests/relay.rs `relay_serves_tls_itself_node_and_client_over_wss` (dev CA from `orrery-relay gen-dev-cert`, node and two clients over `wss://`, a turn with consent) and a stack run with `scripts/stack/stack.py up --tls` (node joined, `orrery machines`/`sessions`, two Ink clients over `wss://`, 2026-10-13, [`stack-walkthrough.md`](../stack-walkthrough.md) "TLS"). Clients trust a private CA with `[cloud] tls_ca` / `ORRERY_TLS_CA` (Ink: `NODE_EXTRA_CA_CERTS`). Not done: deployed behind a real certificate

Landed 2026-10-13 as harness [decision 0045](../../harness/docs/decisions/0045-relay-and-the-ws-wire.md):
`orrery-transport::listener::ws` (`/ws` on the node's HTTP listener), a `{"t":"reply"}` answer to every
request on the pipe and the WebSocket, the `orrery-relay` crate and binary, `orrery node join`
(device code, or `--env-file` for an instance), `orrery login`, `orrery machines`, `orrery sessions`, and
`orrery attach <machine>/<session>` through the relay. Tests: `orrery-transport` `tests/ws.rs`,
`orrery-relay` `tests/relay.rs` (node + relay + two clients, consent from the other, drop and reconnect,
wrong key), `orrery-cli` `tests/cloud.rs` (join against a mock cloud, config into the user layer,
`machines --json`, a turn through the relay with the real binary). Not done by hand yet: relay on
localhost with `orrery attach` in a real terminal, and killing the node to watch it go offline and back.

Done by hand on 2026-10-13 (`.claude/skills/manual-testing/scripts/relay.py`: the real `orrery-relay`, a
mock cloud, two ConPTYs): both terminals attach through the relay and draw each other's turns; the node
killed goes `offline` and comes back `online`, and a new terminal runs a turn through it. Recorded in
`harness/docs/running-locally.md` §12.

Run against the real `orrery-cloud` on 2026-10-13 (`scripts/stack`, [`docs/stack-walkthrough.md`](../stack-walkthrough.md),
harness decision 0047): presence, hints, four terminals on one session through it. Since then a named
client token is checked before the WebSocket upgrade, tickets (`/relay/ticket`) open one machine/session,
and `orrery-relay healthcheck` answers for a container or a unit.

## Depends on

[01 · Node](01-node.md).

## Done when

- An in-process test: node + relay + Rust client run one turn, and a second client answers consent.
- **By hand:** relay on localhost, a node joins, and `orrery attach` reaches it through the relay.
  Kill the node: it shows offline, then reconnects.
- **Non-interactive:** `orrery run -p` against a relayed machine gives the same output as locally.
