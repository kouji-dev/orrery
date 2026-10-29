# 0046 · Sessions in containers on the node, live changes on the wire, git writes by permission

**Status.** accepted, from platform decisions [0006](../../../docs/decisions/0006-sessions-in-containers.md) and [0008](../../../docs/decisions/0008-sign-in-network-relay.md) §4, as platform [plan 07](../../../docs/plans/07-cloud-instance.md) built it on the harness side
**Date.** 2026-10-13
**Amends.** decision [0044](0044-node.md) (a node may hold no in-process session; `sessions.new`, `sessions.end`; what a session reports), decision [0045](0045-relay-and-the-ws-wire.md) §2 and §6 (two more node-level requests; the heartbeat's body; `join --env-file` also starts the node), the `orrery-ext-git` scaffold's "read-only" note (`harness/extensions/crates/orrery-ext-git`)

## Context

`orrery-runner` (platform plan 07) could start a container per session, set a
repository up, cache it, hibernate it and watch its files, and decided whether
a commit or a push was allowed. Nothing in `orrery node` used any of it. A
client could not start a session on a repository at all: `Hello.session =
"new"` opened one in the node's own workspace. The git extension had read-only
verbs only, so "the agent commits and pushes as the permission configuration
allows" had nothing to allow. And the heartbeat said every session was `idle`.

## Decision

1. **`[node]` says where sessions run** (decision 0003: keys, settable by hand):

   | Key | Default | Meaning |
   |---|---|---|
   | `node.sessions` | `"host"` | `"container"`: one Docker container per session (cloud-init writes it on an instance) |
   | `node.idle_minutes` | `15` | a container session idle this long (no client, no run) hibernates |
   | `node.keep_workspace` | `false` | `sessions.end` keeps the session's clone or worktree |
   | `node.image` | universal `:latest` | the base image |
   | `node.orrery_binary` | this binary on Linux | the Linux `orrery` mounted read-only at `/opt/orrery` |
   | `node.workspaces` | `~/.orrery/node/workspaces` | where repositories, worktrees and clones go |

   A wrong value fails `node run` naming the key and the fix.

2. **`sessions.new` starts a session, on a repository or not.** A node-level
   request on every control path (`POST /control`, the pipe, the WebSocket,
   through the relay), beside `sessions.list`:
   `{"t":"sessions.new","id":"…","repo":"<git URL or path>","branch":"…","agent":"…","prompt":"…"}`
   (all optional) → `{ id, machine, repo, branch, workspace }`. `machine` is
   the node's id on the account once joined, its host name before. A URL is
   cloned once under `<workspaces>/repos/` and fetched on the next session; a
   path is used where it is. On a host node the session gets a **worktree** on
   `agent/<session-id>` from `branch` (or the default); on a container node a
   **clone** of its own (`git clone --local`, objects hard-linked), because a
   worktree's `.git` names a host path the container does not have; its
   `origin` is the URL the person named. `agent` names the profile the
   session is built from. `prompt` is submitted as the first turn.
   `{"t":"sessions.end","session":"…"}` ends one: off the table, its container
   removed, its worktree or clone (and branch) removed unless
   `keep_workspace`. `Hello.session = "new"` stays, for the TUI; the ADE and
   the web app use `sessions.new`. `sessions.list` rows gain `state`,
   `needs_you` and `repo`. `session` (optional) asks for the id: the
   control plane's queued `start_session` (`GET /node/commands`, on the
   relay hint `commands`, at start, every 5 minutes and when a heartbeat
   answers `pending_commands`) is a `sessions.new` under the cloud's
   session id, `stop_session` a `sessions.end`; each is acknowledged
   (`POST /node/commands/<id>/ack`), with the reason when it failed.

3. **A container session is `orrery serve` inside, bridged.** On a container
   node, `sessions.new` returns at once with the session on the table; behind
   it: `manifest::resolve` (repo file, else detected) → `Runner::start` →
   `Runner::setup` (installs, then the cache commit) → `orrery serve --listen
   0.0.0.0:7700` **in** the container, from the node's binary at
   `/opt/orrery` (read-only), with the node's user `config.toml` copied in
   (nothing else of `~/.orrery`: no node key, no tokens) → the node attaches to
   it over `/ws` on a loopback-published port, declaring every element (so it
   is on the inner consent board and its own clients answer), and republishes
   its frames on the session's hub (`Hub::publish_agui`), the inner session id
   in `threadId` rewritten to the node's. A client sees one session as usual:
   consent, replay and late-join need nothing new. Progress is the `CUSTOM`
   event `orrery.session.setup` (`phase`: `resolving`, `starting`, `started`,
   `install` with each `line`, `setup` with the `report`, `self-heal`,
   `ready`, `hibernated`, `resumed`, `failed` with the `error`). A turn sent
   before `ready` waits and runs then; any other request is refused, saying
   why. The node remembers its container sessions in
   `~/.orrery/node/sessions.json`; on stop it hibernates them, on start it
   finds them (`Runner::find`) hibernated.

4. **Self-heal on the first run.** When setup fails, the session's first turn
   is a brief (in the manner of decision 0034): what failed and its last
   output, install what is missing, then write `.orrery/environment.toml`
   starting from `propose()` of what was detected, and say in one line what
   was wrong. The file reaches the person as an edit (the agent's write, a
   diff in every client); committing it is theirs. The brief is shown first
   as `orrery.session.setup {phase: "self-heal", brief}`.

5. **Hibernate and resume.** A container session with no attached client, no
   run in flight and no frame for `idle_minutes` is stopped
   (`Runner::hibernate`: its writable layer and workspace stay). The next
   `turn.submit` or `run.send` is queued, the container resumes, `serve`
   restarts with `--resume <inner id>`, and the turn runs.

6. **Live changes are on the wire, for drawing clients.** The node watches
   each session's workspace (`orrery_runner::watch`, 250 ms debounce, counts
   against the git index) and publishes `orrery.session.changes` as an AG-UI
   `CUSTOM` event on its hub: typed as `orrery_proto::SessionChanges`,
   mapped by `orrery_agui::changes_event`, in `@orrery/protocol`, kept by the
   client stores as `changes` (the whole set replaces, `clean` drops), with
   the conformance fixture `ui-changes.jsonl`. Like `orrery.ui.anim`
   (decision 0043 §2) it is **never on the kernel's json output**: `run -p
   --json` carries turn events only. Inside a container the `serve` does not
   watch (`ORRERY_NO_WATCH`); the node watches the workspace from the host.

7. **Git writes are tools, gated by the permission lists.** `orrery-ext-git`
   gains `commit`, `push` and `pr` (through the broker's `spawn` of `git` /
   `gh`; `write = ["$WORKSPACE/.git/**"]`). Whether they run is the ordinary
   policy (`orrery_policy::git::GitPolicy` holds the wording; `orrery-runner`
   re-exports it):
   - **Allow** (`allow = ["tool(git.commit)"]`, or `tool(git.*)`): runs.
   - **Ask**: the consent flow of decision 0041, the prompt one line with the
     exact command and the key that allows it always —
     ``The agent wants to commit to the current branch: `git commit -m "add feature" -- feature.txt`. Allow it? · always allow: [permissions] allow = ["tool(git.commit)"]``.
   - **Deny**: refused, naming the key and the fix.
   - **Nothing names it**: asked. The built-in floor adds `ask =
     ["tool(git.commit)", "tool(git.push)", "tool(git.pr)"]` for each verb no
   layer's rule names, so `tool(*)` alone never lets an agent push.
   `run -p` has nobody to answer: an ask is refused, and the json output says
   so, as for any ask (decision 0041 §4).

8. **The heartbeat says what is happening.** `POST /node/heartbeat` carries
   `{ "sessions": [{ id, title, state, needs_you }], "extensions": [{ id,
   version, source }] }`: `state` is read off each session's frames
   (`running`, `waiting` while a consent prompt is open, `done`, `failed`,
   `idle`), `title` is `repo · branch` when there is one, and `extensions` is
   every compiled-in bundle (`source: "builtin"`) and installed extension (its
   layer).

9. **One line on an instance.** `orrery node join --env-file <file>` enrols,
   then runs `node up --install`: as root on Linux, a system unit
   `/etc/systemd/system/orrery-node.service` (`enable --now`, so the node is
   not a child of cloud-init's own unit); elsewhere the per-user service.

## Consequences

- `orrery-transport`: `Hub::publish_agui`, `Hub::state` / `needs_you` /
  `idle_ms`, `RunState`; `NewSession`, `RepoInfo`, `SessionFactory::create_with`,
  `Sessions::{start, end, node_request, set_machine}`; the pipe answers
  node-level requests too.
- `orrery-runner`: `RunnerConfig::{mounts, publish, env}`, `Runner::{spawn,
  host_port}`; it depends on `orrery-proto` for `SessionChanges`.
- `orrery-cli`: `cmd::node_sessions` (workspaces, containers, the bridge,
  self-heal), `[node]` in `orrery-config::node`.
- The control plane must accept the heartbeat's `extensions` and its states,
  and its cloud-init runs one line (platform plan 07).
- Rules out: a session container with the Docker socket, the node's key or
  its tokens; changes on the json output; an unnamed git push.

## Open questions

- The TUI does not draw `orrery.session.setup` yet: a person attached during
  a long setup sees nothing until the first turn.
- A relayed `attach` ends when the node goes away; it does not wait and
  re-attach.
- A host session on a repository other than the node's workspace is built
  from the node's setup (its workspace layer is not re-read for the worktree).
- Read-only package caches still make some installs fail (the runner's open
  issue); the self-heal turn is then the fix.
