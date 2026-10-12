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

- [ ] Interactive `attach`: the same renderer as bare `orrery`, with full input
- [ ] `[machine/]session` addressing; resolve machines through the control plane
- [ ] `orrery sessions`, `orrery machines` (plus `--json`)
- [ ] `@orrery/client`: transport interface + WebSocket transport; move `channel.ts` to a Node-only entry
- [ ] Ink attaches through the relay

## Depends on

[01 · Node](01-node.md), [02 · Relay](02-relay.md).

## Done when

- **Interactive:** two terminals attached to one relayed session. A turn typed in one shows in both,
  and consent is answered from the other (driven through ConPTY).
- **Non-interactive:** `orrery sessions --json` and `orrery run -p` against a relayed machine.
