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

- [ ] WebSocket listener: one frame per message, unchanged
- [ ] Relay: routes `client ↔ (machine, session)`; one outbound socket per node, multiplexing its sessions
- [ ] Node side: dial out, reconnect with backoff, report presence (online, offline, busy)
- [ ] Pairing: `node join` shows a device code; the control plane approves it ([`plans/03`](03-cloud.md))
- [ ] Settle E2E (platform decision); if yes, a Noise channel between the client device key and the node key
- [ ] Self-host packaging: one binary, one config file, TLS through a reverse proxy or built in

## Depends on

[01 · Node](01-node.md).

## Done when

- An in-process test: node + relay + Rust client run one turn, and a second client answers consent.
- **By hand:** relay on localhost, a node joins, and `orrery attach` reaches it through the relay.
  Kill the node: it shows offline, then reconnects.
- **Non-interactive:** `orrery run -p` against a relayed machine gives the same output as locally.
