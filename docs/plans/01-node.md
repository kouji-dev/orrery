# 01 · Node: `orrery serve` → `orrery node`

## Target

One long-running `orrery node` per machine. It holds many sessions, refuses clients without a token,
survives logout and reboot, and is the only runtime anywhere: your PC, any machine you connect, a cloud
VPS.

## Today

`harness/core/crates/orrery-cli/src/cmd/serve.rs` runs **one** session in the foreground over two
listeners sharing one `Hub`:
- a pipe (`orrery-transport/src/listener/{pipe,frame}.rs`): `Hello`/`HelloAck`, then AG-UI frames out
  and `orrery_proto::Request` in;
- HTTP+SSE (`listener/http.rs`): `/run`, `/events`, `/control`.

Already works:
- many watchers on one session (`Hub::subscribe`);
- late-join replay from an 8192-frame ring;
- first consent answer wins (`ConsentLedger`, `orrery-cli/src/session.rs` `HubPrompter`);
- the session outlives its clients;
- a SQLite session store (`orrery-ext-session-sqlite`).

Gaps:
1. No auth on the pipe or on HTTP (`token: None`).
2. `Hello.session` is ignored, so a serve holds one session.
3. No daemon.
4. `attach` is watch-only and exits after one run (`cmd/attach.rs`).
5. Pipe clients never register as consent answerers (`orrery-client-host/src/answerers.rs`), so serve
   denies every prompt when only pipe clients are attached.
6. The late-join `resync_ui` goes to every client, and nothing falls back to the store past the ring.
7. The lease `endpoint` is never written (`orrery-harness/src/build.rs`).

## New

`orrery node up|down|status|join`; a node key pair under `~/.orrery/node/`; many sessions per node.

## Work

- [x] Sessions table in the `Hub`; `Hello.session` selects one, `new` starts one; `sessions.list` on `/control`
- [x] Node key pair and issued client tokens; loopback without a token stays for the local TUI
- [x] Pipe clients register as answerers (gap 5)
- [x] Late-join snapshot to the joiner only, falling back to the store past the ring (gap 6, harness decision 0006)
- [x] Write the lease endpoint (gap 7)
- [x] `orrery node up|down|status`: a Windows user startup task or service, systemd on Linux, launchd on macOS
- [x] Harness decision + plan for the node in `harness/docs` (amends harness plans 08 and 17)

Landed 2026-10-12 as harness [decision 0044](../../harness/docs/decisions/0044-node.md).
The sessions table lives beside the `Hub` (`orrery_transport::node::Sessions`), not inside it.
`orrery node token --name <client>` issues tokens; `ORRERY_NODE_TOKEN` carries one (`ORRERY_TOKEN` is the
client role's). `orrery attach [machine/]session` is the interactive TUI; `machine/` other than this one
is refused until the relay (plan 02). `node join` is not built: it belongs with enrolment (plan 03).
*Since 2026-10-13 (harness decision 0045): `node join` is built with plan 02, and `machine/` reaches
other machines through the relay.*

## Depends on

Nothing.

## Done when

- **Interactive:** `orrery node up`, then `orrery attach` from two terminals on one session. Both see a
  turn, and the second answers a consent prompt.
- **Non-interactive:** `orrery run -p` and `--json` are unchanged. `orrery node status --json` lists
  the sessions.
- A client without a token is refused, and the message says how to get one.
