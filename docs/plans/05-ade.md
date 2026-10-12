# 05 · ADE chat on the harness

## Target

The ADE has a chat panel on the harness, attached to a session on the local node or on any machine
through the relay. Its terminals stay for external agents (Claude Code, Codex, pi). A remote session
looks the same as a local one.

## Today

- Agents run in PTYs: `ade/src-tauri/src/runtime/`, `agents/adapters/*`, xterm in
  `ade/src/app/workspace/terminal.component.ts`.
- No chat UI, and no harness integration. The ADE's own `orrery` CLI only has `hook`
  (`ade/src-tauri/src/cli/mod.rs`).
- `harness/clients/ade/README.md` reserves the slot for an ADE renderer on `@orrery/client`.

## New

- A chat component on `@orrery/client`, in Angular + kouji-ui.
- It is written once, to be reused by the web app ([`plans/06`](06-phone.md)).

## Work

- [x] Chat component on the TS SDK: messages, tool lines, reasoning, consent, status, the mark (`@orrery/anim` browser entry: SVG drawn directly, no resvg)
- [x] Passes `harness/clients/conformance` (every Tier 1 element, harness decision 0042)
- [ ] ADE panel: pick a machine and session, or start one on the local node
- [ ] Start a local node from the ADE when none is running
- [ ] E2E spec for the panel (`playwright test e2e/<chat>.spec.ts`)

## Depends on

[01 · Node](01-node.md). Relayed sessions also need [02 · Relay](02-relay.md).

## Done when

- The chat panel runs a fixture turn on the local node and answers consent.
- The same panel attaches to a relayed machine.
- A turn typed in the ADE shows in an attached TUI, and the other way round.
