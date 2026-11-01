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
- `harness/clients/ade/README.md` reserves the slot for an ADE renderer on `@getorrery/client`.

## New

- A chat component on `@getorrery/client`, in Angular + kouji-ui.
- It is written once, to be reused by the web app ([`plans/06`](06-phone.md)).

## Work

- [x] Chat component on the TS SDK: messages, tool lines, reasoning, consent, status, the mark (`@getorrery/anim` browser entry: SVG drawn directly, no resvg)
- [x] Passes `harness/clients/conformance` (every Tier 1 element, harness decision 0042)
- [x] ADE panel: pick a machine and session, or start one on the local node (`ade/src/app/harness-chat/`; README: [`harness/clients/ade`](../../harness/clients/ade/README.md))
- [x] Start a local node from the ADE when none is running (`ade/src-tauri/src/harness/`: `orrery node up`, frames over IPC since the node sends no CORS headers)
- [x] E2E spec for the panel (`playwright test e2e/harness-chat.spec.ts`, a scripted node from the conformance fixtures)
- [x] Verified against a real `orrery node` (fixture provider) in the running app, and a relayed machine — 2026-10-13, the debug ADE over CDP: a local node it started (turn + consent), Orrery Cloud sign-in and a session through the real `orrery-relay` (turn + consent answered in the ADE, settled in an attached ratatui), deck, Needs you, keymap presets, the updater against a mock feed, live changes and setup on host and container sessions; three ADE bugs fixed (stale local node, a local repository path sent to another machine, a `sessions.new` refusal hidden by the fallback). Evidence and what stays open: [`release-readiness.md`](../release-readiness.md) §5
- [x] A new session takes its repository on the wire: `sessions.new {repo, branch, agent, prompt}` (Rust `harness_session_new`, and on a machine through the relay), the node's `{id, machine, repo, branch}` back; older nodes fall back to the `sessions.list` diff
- [x] Deck (design App-01): every agent on one rail — external agents and harness sessions (local node, relayed machines) — ordered blocked → running → waiting → done, j / k walk, ⌥N next blocked, Spawn; Deck ↔ Full IDE in the top bar (`ade/src/app/deck/`, `e2e/deck.spec.ts`)
- [x] Needs you (App-04): the pill with the count across agents, the list, jump to the conversation, answer inline (harness consent through `@getorrery/client`, external agents through the hook bridge), a prompt settled elsewhere leaves by itself (`ade/src/app/needs-you/`, `e2e/needs-you.spec.ts`)
- [x] Keys (ADE-10) through the command registry, two presets, Settings → Keymap shows the registry; clashes in one table (`ade/docs/keys.md`)
- [x] Relayed sessions: sign in from Settings → Orrery Cloud (device code; token in an owner-only file under the app data dir, `src-tauri/src/cloud/`), machines and sessions from the cloud, attach through the relay, New session on a machine; offline / refused / unreachable say what to do (`e2e/relay-session.spec.ts`)
- [x] Updates (ADE-12): the toast swaps for the installer banner (preparing → installing → restarting), "Later" remembered per version, the digest of every skipped release after an update
- [x] Live changes and setup (platform plan 07, harness decision 0046): the chat tab's rail lists the session's live changes (`streaming from <machine>` / `pushed · PR #n`, a file opens its diff) and a "Setting up" block until the first turn; the tab's bar says `setting up` / `setup failed`; each harness card on the deck carries its file count and setup state; "Changes" (bar, deck header, a file in the rail) opens the session's changes review in agent mode, in place — the files, and the diff (the worktree's own for a session on this machine, else the conversation's edits) — never the Full IDE (readiness entry 123; vitest `deck.spec.ts`, `harness-chat.spec.ts`, e2e `deck.spec.ts`; seen in the real app)
- [x] Initial bundle back under the 2.5 MB budget (2.14 MB: the WebGL terminal renderer and the ticket page's rich editor load on first use; the deck and the chat were already deferred)

## Depends on

[01 · Node](01-node.md). Relayed sessions also need [02 · Relay](02-relay.md).

## Done when

- The chat panel runs a fixture turn on the local node and answers consent. (e2e, scripted node)
- The same panel attaches to a relayed machine.
- A turn typed in the ADE shows in an attached TUI, and the other way round.
