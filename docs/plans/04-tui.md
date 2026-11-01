# 04 · TUI on any machine

## Target

`orrery attach` opens the full TUI (ratatui or Ink) on any session, on any machine, local or through
the relay. Typing, steering and answering consent work exactly as they do in bare `orrery`.

## Today

- ratatui is linked into the `orrery` binary.
- Ink is a Node process, attaching over HTTP or `orrery-client/1` (`harness/clients/ink/src/index.tsx`).
- `attach` is watch-only, with one `--submit`, and exits at the first `RUN_FINISHED`
  (`harness/core/crates/orrery-cli/src/cmd/attach.rs`).

## New

- Address form `[machine/]session` for `orrery attach`.
- `orrery sessions` and `orrery machines` to list what you can attach to.
- The TS SDK gets a pluggable transport, with WebSocket, so Ink reaches relayed machines.

## Work

- [x] Interactive `attach`: the same renderer as bare `orrery`, with full input — on this machine since harness decision 0044; through the relay the same code path over a WebSocket (decision 0045); driven through ConPTY on 2026-10-13 (`.claude/skills/manual-testing/scripts/relay.py`: two terminals on one relayed session; node killed → offline → back; `harness/docs/running-locally.md` §12)
- [x] `[machine/]session` addressing; resolve machines through the control plane (by name or id; harness decision 0045)
- [x] `orrery sessions`, `orrery machines` (plus `--json`: the control plane's body verbatim)
- [x] `@getorrery/client`: transport interface + WebSocket transport; move `channel.ts` to a Node-only entry
- [x] Ink attaches through the relay — `--endpoint wss://<relay>/client/<machine-id>/<session>` with `--token` or `ORRERY_CLOUD_TOKEN`, and the WebSocket transport resolves requests with their replies (harness decision 0045). Run 2026-10-13 against the real `orrery-relay` serving TLS (`stack.py up --tls`): two Ink clients in ConPTYs on one session, a fixture turn typed in A, `builtin.bash` consent drawn in B and answered there (`y`), the turn finished in both. Fixed on the way: a refused upgrade (401) or an untrusted certificate left Ink on an empty screen forever (Node's global WebSocket fires `error`, never `close`), and a relay refusal (`HelloAck.refused`) was taken for a welcome; now both exit 1 with what to do (`sdk-ts` test/transport.test.ts, `ink` test/smoke.test.tsx)

## Depends on

[01 · Node](01-node.md), [02 · Relay](02-relay.md).

## Done when

- **Interactive:** two terminals attached to one relayed session. A turn typed in one shows in both,
  and consent is answered from the other (driven through ConPTY).
- **Non-interactive:** `orrery sessions --json` and `orrery run -p` against a relayed machine.
