# 0045 · The relay, the WebSocket wire, and a reply to every request

**Status.** accepted, from platform decisions [0001](../../../docs/decisions/0001-one-runtime-many-machines.md), [0007](../../../docs/decisions/0007-providers-configured-centrally.md) and [0008](../../../docs/decisions/0008-sign-in-network-relay.md), as platform [plan 02](../../../docs/plans/02-relay.md) built it; §5 amended and §6 put behind the `cloud` feature by [0058](0058-requests-carry-who-sent-them.md) and [0059](0059-cloud-is-a-cli-feature.md)
**Date.** 2026-10-13
**Amends.** [plan 08](../plans/08-protocol-transport.md) (a fourth listener; requests on a byte stream get an answer); decision [0044](0044-node.md) §7 (`machine/` other than this one now goes through the relay) and its open question on `Control::watch` over a pipe (a reply path now exists)

## Context

A node (decision 0044) served its sessions on a pipe and on HTTP+SSE, both
on its own machine or behind a port someone opens. Platform decision 0008
says nothing may reach an instance but the control plane and the relay: the
node dials out. The TS SDK already spoke a WebSocket (`transport-ws.ts`),
waiting for a server. And a request sent on a pipe had no answer on the wire:
what it did showed up as frames, but what it *said* (`sessions.list`, the
first value of a `state.watch`, a refusal) was lost.

## Decision

1. **A WebSocket listener, the pipe's protocol one frame per message.**
   `orrery-transport::listener::ws`: `GET /ws`, mounted on the node's HTTP
   listener (one port serves `/run`, `/events`, `/control`, `/ws`). A `Hello`
   in, a `HelloAck` out, AG-UI frames out, control requests in. JSON text
   only, whatever the `Hello` asks for. The token rides the `Hello`
   (`token`, for a browser), an `Authorization: Bearer` header or `?token=`;
   the rule is decision 0044's (loopback needs none). A client that draws
   `consent` is on the consent board while connected, as on the pipe. The
   protocol itself is `listener::channel::serve_channel`: a stream of
   incoming messages and a sender of outgoing ones, so a socket and a relayed
   client are served by the same code.
2. **Every request gets a reply.** On the WebSocket and on the pipe, each
   control request is answered, after it is handled, by
   `{"t":"reply","reqId":"<its id>","ok":true,"value":…}` or
   `{"t":"reply","reqId":"…","ok":false,"error":"what to do"}`
   (`orrery_transport::reply`). A frame always has `seq` and never `t`; a
   reply has `t` and never `seq`, so a reader that does not know replies
   skips them (the Rust pipe reader and the TS frame filter do). Over HTTP the
   `POST /control` body is the reply's `value` and a non-2xx status is
   `ok: false`. The message channel also answers the node's own
   `{"t":"sessions.list"}` and, from loopback only, `{"t":"node.stop"}`.
3. **The relay is `orrery-relay`, one binary.** Configured by flags,
   environment (`RELAY_LISTEN`, `CLOUD_URL`, `RELAY_TOKEN`, `RELAY_TLS_CERT`,
   `RELAY_TLS_KEY`) or one TOML file; TLS built in when given a certificate,
   else behind a reverse proxy. Routes: `GET /info` (`{cloud_url}`), the
   node's socket `GET /node`, a client's `GET /client/<machine>[/<session>]`,
   and `POST /hint` for the control plane. It keeps nothing but routing.
4. **A node dials out and keeps one socket.** It presents its node token
   (`Authorization: Bearer`); the control plane's `/relay/verify` says which
   machine and account it is and returns the machine's paired public key; the
   relay sends a nonce and the node signs `orrery-relay:<machine>:<nonce>`
   with its Ed25519 key. A wrong signature is turned away. Clients are
   multiplexed over the socket in envelopes (`open`, `data`, `close`, `hint`;
   `orrery_relay::protocol`) whose body is the client's message unchanged. A
   dropped socket is dialled again after 1 s, doubling to 30 s; a refused
   token is renewed through `/node/auth` (a signature by the same key). The
   relay reports presence (`/relay/presence`) when a node comes and goes.
5. **A client is let in by its account.** It presents the client token
   `orrery login` stored; the control plane says whose it is (answers cached
   60 s), and the relay joins it only to a connected machine of that account,
   else refuses with a `HelloAck` that says the machine is offline and names
   `orrery machines`. The node admits a relayed client on the relay's word
   (`Admission::Relayed`) and checks no token of its own. **The one thing the
   relay changes is the `Hello`'s `token`, which it removes**: a control plane
   credential has no business on a machine. A client more than 4096 messages
   behind is dropped and re-attaches with `since`.
6. **The CLI.** `orrery node join <relay>` (device code against the cloud the
   relay names at `/info`, or `--cloud`; `--env-file` for a cloud instance's
   one-time join file) keeps `~/.orrery/node/cloud.json` owner-only; a joined
   `orrery node run` dials the relay, heartbeats every 30 s and fetches
   `/node/config` at start, every 5 minutes and on a relay `hint`.
   `orrery login <relay>` keeps `~/.orrery/cloud.json`; `orrery machines` and
   `orrery sessions` (`--json`: the control plane's body verbatim) list what
   it can reach; `orrery attach <machine>/<session>` resolves the machine by
   name or id and attaches through the relay, the whole TUI at a terminal and
   one watched run otherwise.
7. **Configuration from the cloud is the user layer** (decision 0003,
   platform decision 0007). The fetched `config.toml` is merged into
   `~/.orrery/config.toml` key by key (`orrery_config::cloud::apply`): a key
   typed here by hand is never overwritten; a key the cloud wrote and no
   longer sends is removed (recorded in `~/.orrery/node/cloud-keys.json`);
   everything else in the file, comments included, stays. The file is written
   owner-only (`0600`; the profile ACL on Windows). The relay never carries
   configuration or keys.

## Consequences

- Invariants unchanged. Platform invariant 2 holds: secrets reach the node
  from the control plane over HTTPS with the node token, never through the
  relay.
- The control plane's `/relay/verify` answers `public_key` for a node token
  (additive).
- `PipeClient::next_message` and `WsRequests::request` hand a client its
  replies; `PipeFrames::next_frame` and `WsFrames::next_frame` step over them.
- A heartbeat reports every session as `idle`: the node's table does not know
  whether a run is going. "Needs you" therefore comes only from
  `/node/notify`, not from the heartbeat, until it does.

## Open questions

- End-to-end encryption stays "not for now" (platform decision 0008).
- Revocation is as fast as the relay's 60 s verification cache.
- `orrery run -p` against a relayed machine (plan 02's last "done when") is
  `orrery attach <machine>/<session> -p`; a `run --machine` spelling is not
  built.
- The control plane does not call the relay's `/hint` yet; nodes rely on the
  5-minute refresh.
- cloud-init joins an instance (`node join --env-file`) but does not start
  its node; a system unit for instances is to be settled with plan 07.
