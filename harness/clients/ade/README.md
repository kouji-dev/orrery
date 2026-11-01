# ADE renderer — pointer

There is no crate or package here. The ADE's renderer lives inside
[`kouji-dev/orrery-ade`](https://github.com/kouji-dev/orrery-ade) (paths below are in that repository): a chat tab on the harness
(platform plan [05](../../../docs/plans/05-ade.md)). This folder exists so the
one-renderer-per-folder rule in [`../README.md`](../README.md) has no hole in it.

It is a client like any other: it attaches to a session over a transport and
draws what the AG-UI stream tells it to. It gets no privileged path into the
kernel. Its terminals stay for the external agents (Claude Code, Codex, pi);
the chat tab is the harness's own.

## What it mounts

| Piece | Where | What |
|---|---|---|
| `orrery-chat` | [`@getorrery/chat`](../chat-angular) | The whole session: every Tier 1 element |
| `orrery-session-rail` | `@getorrery/chat` | Plan, live changes, agents, context, "open in", projected into the chat |
| `app-harness-chat-panel` | `src/app/harness-chat/` | A tab (`Tab.kind = "chat"`): the picker, or the chat on the picked session |
| `app-harness-session-picker` | same | This machine's node and its sessions, the account's machines and their sessions (through the relay), or a new session on either (repository first) |
| `app-session-changes` | `src/app/harness-chat/` | The changes review, in place of the conversation (bar's or deck's **Changes**, a file in the rail): the live files and the diff, drawn by `@getorrery/chat`'s edit card; the worktree's own diff for a session on this machine (`harness_file_diff`); an external agent's review passes its worktree's files as `rows` instead |
| `app-agent-changes` | `src/app/deck/` | An external agent's **Changes** on the deck: its worktree's files (`agent_changes`, kept live by the watcher) and diff (`agent_diff`) drawn by `app-session-changes`, in place of its terminal; **Open in Full IDE** is the secondary action (blame, commits, inline review) |
| `app-deck` | `src/app/deck/` | The deck (design App-01): every agent on one rail — external agents and harness sessions, local or relayed — and the selected one's conversation |
| `app-needs-you-pill` | `src/app/needs-you/` | Needs you (App-04): every prompt waiting, across agents, answered inline |
| `app-cloud-sign-in`, `app-cloud-machines` | `src/app/cloud/` | Orrery Cloud: the device-code sign-in, the machines and sessions (Settings → Orrery Cloud, and the picker) |

The chat is the same component the web app and the phone embed (platform
decision 0002 §4); the ADE only says which session and where it runs. The
deck's detail pane mounts the same panel on the selected session. The
panel is loaded with `@defer` on the first chat tab, so `@getorrery/chat` and
`@getorrery/client` stay out of the initial bundle.

Open one with the command palette: **New Harness Chat…** (`chat.open`).

## How it attaches

Both routes end in `sessionConnection(AguiSession, "[machine/]session")`
(`@getorrery/chat`), which declares `orrery-chat` and the Tier 1 set it draws
(`TIER1`) before it attaches (harness decisions 0041 §2, 0042).

**This machine.** `src-tauri/src/harness/mod.rs`:

1. `harness_node_ensure` reads `~/.orrery/node/node.json`; if no node answers
   `sessions.list`, it runs `orrery [--workspace <repo>] node up` and reads it
   again. The binary is `ORRERY_HARNESS_BIN`, else the first `orrery` on PATH
   that answers `node status --json` (the installed ADE under
   `%LOCALAPPDATA%\Programs\Orrery` — `orrery-ade.exe` from 0.25.0, `Orrery.exe`
   before, the same image name as the harness CLI — is never run). `ORRERY_HARNESS_ARGS` adds flags (a fixture provider in a test).
2. The webview gets the node's loopback HTTP endpoint (no token on loopback,
   platform plan 01).
3. Frames: the node's HTTP listener sends no CORS headers, so the webview
   cannot `fetch` it. `GET /events` and `POST /control` run on the Rust side
   (`harness_events`, `harness_control`, loopback only) and the frames reach
   the webview over a Tauri `Channel`, untouched. In TS this is
   `NodeIpcTransport`, an `@getorrery/client` `Transport`; `AguiSession.over(it)`
   is the session.
4. A new session: `harness_session_new` asks `sessions.new {repo, branch,
   agent, prompt}` and returns the node's `{id, machine, repo, branch}`; the
   node runs the prompt itself (`prompted`). A node without `sessions.new`
   falls back to `?session=new` and the id `sessions.list` gained (no
   repository, and the chat sends the first message once attached).

**Another machine.** Through the relay, with the ADE's own sign-in to Orrery
Cloud (`src-tauri/src/cloud/`), the same flow as `orrery login <relay>`:

1. Settings → Orrery Cloud (or the picker's "Another machine"): the relay's
   address; the relay names its cloud at `GET /info`; a device code
   (`/pair/start {kind: "client"}`) the person approves in the web app, polled
   (`/pair/poll`, RFC 8628's `slow_down` honoured).
2. The client token is kept by the Rust side in one owner-only file,
   `<app data>/cloud/sign-in.json` (`0600` on unix; the user's profile ACL on
   Windows), never in the webview's storage and never in memory only.
   `cloud_status` tells the webview whether it is signed in, never the token.
3. `GET /machines` and `/sessions` run on the Rust side (bearer token, no CORS
   for the ADE's origin). A refused token says to sign in again; an
   unreachable cloud says to check the address; an offline machine says
   `orrery node up` there.
4. Attaching: `cloud_relay_ticket(machine, session)` hands the webview
   `wss://<relay>/client/<machine>/<session>` and the token for that one
   socket's `Hello` (a browser cannot set a header on a WebSocket); the relay
   strips it before the machine sees anything (harness decision 0045 §5).
   `AguiSession.connect({ kind: "ws", url, token })`.
5. A new session on a machine: `sessions.new` on `/client/<machine>`; an older
   node falls back to a `Hello` naming the session `new` and the
   `sessions.list` diff. A container node that holds no session yet lets the
   socket in on no session for this (release-readiness entry 114; the node's
   own `/ws` follows the same rule, entry 118); an attach to a session the
   node is still creating is held until it is up (entry 115), and a refused
   attach shows the node's reason and a fix in the chat (entry 119).

A remote session draws exactly like a local one: same component, same
transport contract, only the address differs.

## The deck and Needs you

The deck shows every agent: the runtime's external agents (PTYs) and every
harness session `HarnessFleetService` reaches — this machine's node when one
runs (the deck never starts one) and, when signed in, the account's sessions on
other machines. Each harness session has a passive watcher (`fleet-watchers.ts`,
loaded on first use): one more client that replays the session from the start
and folds its frames into running / done / the consent prompts waiting. That is
how Needs you knows a prompt was raised before the ADE looked, and lets go of
one another client answered first (the `orrery.consent.resolved` frame; the
host refuses a late answer, harness decision 0041). External agents' prompts
come from the hook bridge, as before, and are answered through it.

**Changes** in the deck's header is a view of agent mode for every card
(release readiness entries 123 and 126): a harness session's live changes, or
an external agent's worktree (git status and its diff against HEAD), drawn by
the same `app-session-changes` in place of the conversation or the terminal
(which stays attached, hidden). Esc or Back to chat returns. The Full IDE is
reached only on ask: the header's **Full IDE**, or the review's **Open in Full
IDE** for an external agent.

Keys: `docs/keys.md` (j / k walk the rail, ⌥N the next blocked card).

## Which Tier 1 elements come from `@getorrery/chat`

All of them. The ADE draws none itself:
`layout`, `banner`, `thread`, `message`, `input`, `footer`, `status`,
`overlay`, `dock`, `consent`, `trust`, `toast`, `retry`, `update`, `exit`,
`notify`, `mode` — the set in harness decision 0042, declared at attach from
`@getorrery/chat`'s `TIER1`. Consent is answered from the chat's consent card
(`orrery-consent`): the first answer from any attached client wins (harness
decision 0041).

## Tests

- `src/app/harness-chat/harness-chat.spec.ts` (vitest): the IPC transport,
  the service (node start, failure, `sessions.new` and its fallback, local and
  relayed; the relay's client route and the token in the hello), the picker and
  the attach flow, against `FixtureHarnessBackend` (a scripted node, cloud and
  relay).
- `src/app/deck/deck.spec.ts`, `needs-you/needs-you.spec.ts`,
  `commands/keymap.spec.ts` (vitest): the deck's order and walk, the fleet and
  its watchers (a prompt settled elsewhere), Needs you's count and answers,
  the ADE-10 key table; an external agent's changes review (`app-agent-changes`:
  the worktree's files, its diff, re-read on a scan).
- `e2e/deck.spec.ts`, `needs-you.spec.ts`, `relay-session.spec.ts`: the
  same in the app, the cloud and the relay played in the page (a WebSocket
  that speaks the relay's client route).
- `e2e/harness-chat.spec.ts` (Playwright, dev server): the same flow in the
  app, the node played from the `consent-prompt` conformance scenario
  (`window.__ORRERY_HARNESS_FIXTURE__`, read by dev builds only).
- `src-tauri/src/harness/mod.rs` unit tests: loopback-only, SSE framing,
  `sessions.new` and the list-diff fallback, `node.json`, never running the
  installed app. `src-tauri/src/cloud/mod.rs`: the token store (round
  trip, owner-only, a broken file), relay addresses, the poll codes, errors
  that say what to do.

No paid API anywhere: the fixture provider, or a scripted node.
