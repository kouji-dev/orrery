# ADE renderer — pointer

There is no crate or package here. The ADE's renderer lives inside
[`../../../ade/`](../../../ade): a chat tab on the harness
(platform plan [05](../../../docs/plans/05-ade.md)). This folder exists so the
one-renderer-per-folder rule in [`../README.md`](../README.md) has no hole in it.

It is a client like any other: it attaches to a session over a transport and
draws what the AG-UI stream tells it to. It gets no privileged path into the
kernel. Its terminals stay for the external agents (Claude Code, Codex, pi);
the chat tab is the harness's own.

## What it mounts

| Piece | Where | What |
|---|---|---|
| `orrery-chat` | [`@orrery/chat`](../chat-angular) | The whole session: every Tier 1 element |
| `orrery-session-rail` | `@orrery/chat` | Plan, live changes, agents, context, "open in", projected into the chat |
| `app-harness-chat-panel` | `ade/src/app/harness-chat/` | A tab (`Tab.kind = "chat"`): the picker, or the chat on the picked session |
| `app-harness-session-picker` | same | This machine's node and its sessions, a relayed `machine/session`, or a new session (repository first) |

The chat is the same component the web app and the phone embed (platform
decision 0002 §4); the ADE only says which session and where it runs. The
panel is loaded with `@defer` on the first chat tab, so `@orrery/chat` and
`@orrery/client` stay out of the initial bundle.

Open one with the command palette: **New Harness Chat…** (`chat.open`).

## How it attaches

Both routes end in `sessionConnection(AguiSession, "[machine/]session")`
(`@orrery/chat`), which declares `orrery-chat` and the Tier 1 set it draws
(`TIER1`) before it attaches (harness decisions 0041 §2, 0042).

**This machine.** `ade/src-tauri/src/harness/mod.rs`:

1. `harness_node_ensure` reads `~/.orrery/node/node.json`; if no node answers
   `sessions.list`, it runs `orrery [--workspace <repo>] node up` and reads it
   again. The binary is `ORRERY_HARNESS_BIN`, else the first `orrery` on PATH
   that answers `node status --json` (the installed ADE, also `orrery.exe`, is
   never run). `ORRERY_HARNESS_ARGS` adds flags (a fixture provider in a test).
2. The webview gets the node's loopback HTTP endpoint (no token on loopback,
   platform plan 01).
3. Frames: the node's HTTP listener sends no CORS headers, so the webview
   cannot `fetch` it. `GET /events` and `POST /control` run on the Rust side
   (`harness_events`, `harness_control`, loopback only) and the frames reach
   the webview over a Tauri `Channel`, untouched. In TS this is
   `NodeIpcTransport`, an `@orrery/client` `Transport`; `AguiSession.over(it)`
   is the session.
4. A new session: `harness_session_new` opens `?session=new` and names the id
   `sessions.list` gained (the node does not say it in the answer).

**Another machine.** `AguiSession.connect({ kind: "ws", url, token })`: the
relay's WebSocket, straight from the webview, with `machine` and `session` in
the `Hello`. The relay address is remembered; the token is held for the run
only, until device pairing (platform decision 0008) lands.

A remote session draws exactly like a local one: same component, same
transport contract, only the address differs.

## Which Tier 1 elements come from `@orrery/chat`

All of them. The ADE draws none itself:
`layout`, `banner`, `thread`, `message`, `input`, `footer`, `status`,
`overlay`, `dock`, `consent`, `trust`, `toast`, `retry`, `update`, `exit`,
`notify`, `mode` — the set in harness decision 0042, declared at attach from
`@orrery/chat`'s `TIER1`. Consent is answered from the chat's consent card
(`orrery-consent`): the first answer from any attached client wins (harness
decision 0041).

## Tests

- `ade/src/app/harness-chat/harness-chat.spec.ts` (vitest): the IPC transport,
  the service (node start, failure, new session, relay hello), the picker and
  the attach flow, against `FixtureHarnessBackend`, a scripted node.
- `ade/e2e/harness-chat.spec.ts` (Playwright, dev server): the same flow in the
  app, the node played from the `consent-prompt` conformance scenario
  (`window.__ORRERY_HARNESS_FIXTURE__`, read by dev builds only).
- `ade/src-tauri/src/harness/mod.rs` unit tests: loopback-only, SSE framing,
  the new session's id, `node.json`, never running the installed app.

No paid API anywhere: the fixture provider, or a scripted node.
