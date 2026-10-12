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

- [ ] Sessions table in the `Hub`; `Hello.session` selects one, `new` starts one; `sessions.list` on `/control`
- [ ] Node key pair and issued client tokens; loopback without a token stays for the local TUI
- [ ] Pipe clients register as answerers (gap 5)
- [ ] Late-join snapshot to the joiner only, falling back to the store past the ring (gap 6, harness decision 0006)
- [ ] Write the lease endpoint (gap 7)
- [ ] `orrery node up|down|status`: a Windows user startup task or service, systemd on Linux, launchd on macOS
- [ ] Harness decision + plan for the node in `harness/docs` (amends harness plans 08 and 17)

## Depends on

Nothing.

## Done when

- **Interactive:** `orrery node up`, then `orrery attach` from two terminals on one session. Both see a
  turn, and the second answers a consent prompt.
- **Non-interactive:** `orrery run -p` and `--json` are unchanged. `orrery node status --json` lists
  the sessions.
- A client without a token is refused, and the message says how to get one.
