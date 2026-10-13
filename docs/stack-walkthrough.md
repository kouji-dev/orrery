# The whole platform on one machine: walkthrough

The real `orrery-cloud`, the real `orrery-relay`, a real `orrery node` joined by device code, the real
`orrery` CLI signed in, and ratatui terminals in ConPTYs through the relay. Fixture provider only, no paid
call. Run on Windows 11, Docker 29.2, 2026-10-13 (branch `feat/harness_claude-0917`).

## Run it

```powershell
# Host node (sessions on worktrees). Streams: one per model pass, the last repeats.
$S = "harness/clients/conformance/streams"; $T = "scripts/stack/streams"
scripts/stack/up.ps1 --stream $S/text-turn.jsonl --stream $S/tool-call-consent.jsonl `
  --stream $T/after-tool.jsonl --stream $T/commit.jsonl --stream $T/after-tool.jsonl `
  --stream $T/push.jsonl --stream $T/after-tool.jsonl
python scripts/stack/walkthrough.py host
scripts/stack/down.ps1

# Container node (sessions in Docker, the glibc stand-in image), idle after 20 s
scripts/stack/up.ps1 --container --idle-minutes 1 --idle-secs 20   # builds a Linux orrery in Docker, or --linux-bin <path>
python scripts/stack/walkthrough.py container
scripts/stack/down.ps1
```

`up.sh` / `down.sh` are the same for Linux and macOS. `up` prints a **magic link** (`SIGN IN -> …`): open
it and the browser is signed in to the API (the web app is `pnpm -C cloud/web dev:stack`, which another
agent owns). Everything lives in `.stack/` (gitignored): `bin/` (private copies of the three binaries,
never the shared target's files), `data/orrery-cloud.db`, `home/` (the node's and the CLI's `HOME`, never
yours), `ws/` (a git repository with a bare `origin.git`), `logs/`. `down` stops the PIDs in
`.stack/state.json` only, after checking each still runs one of `.stack/bin`'s copies, and removes the
Docker containers and networks the node labelled `orrery.stack=.stack`. The Linux build caches in the
Docker volumes `orrery-stack-cargo` and `orrery-stack-target` (remove them with `docker volume rm` when
done).

What `up` does: free ports (8787 / 8790, or the next free one); `orrery-cloud` with `CLOUD_DEV=1`, a
file database and `RELAY_TOKEN`; `orrery-relay --cloud … --relay-token …`; signs itself in with a magic
link read off the cloud's log (the session cookie kept as a bearer); `orrery node join <relay> --json`,
reads the device code, approves it with `POST /pair/approve`; `orrery login <relay>`, approved the same
way; `orrery node run` with the fixture streams; waits for the machine to be `online`.

## Host node: results (30 / 30 pass)

| # | Step | Result |
|---|---|---|
| 1 | `orrery machines` | `stack-node online windows` |
| 2 | `orrery sessions` | the node's first session, `idle` |
| 3 | `PUT /config permissions.shell = "ask"` (the web app's per-action form) | 200; the relay's `hint {config}` made the node fetch it: in `~/.orrery/config.toml` in **0.0–0.3 s** |
| 4 | `POST /sessions {repo: .stack/ws, agent: main, prompt}` | 202, `woken: true`, `attach_url`, `attach_ws_url` |
| 5 | the node runs `start_session` under the cloud's id | worktree on `agent/<id>`; first turn `done`; heartbeat reports `done` and the row keeps `repo` / `agent` |
| 6 | `orrery attach stack-node/<id>` in two ConPTYs (A, B) | both draw the session through the relay |
| 7 | A types "clean the build" → `builtin.bash rm -rf target` | the consent bar (`y allow once …`) in A **and** B; the cloud row turns `waiting`, the machine `needs` in **0.3 s** (heartbeat on change) |
| 8 | A and B detach | the node **holds** the prompt (`needs_you`, 0 clients), not denied |
| 9 | terminal C attaches late | it is replayed the open prompt; `y` from C: the turn goes on |
| 10 | C: "commit the note" → `git.commit` | asked with the exact command and `tool(git.commit)`; terminal D attaches, sees the same prompt, answers `y`: commit `add note` on `agent/<id>` |
| 11 | D: "push it" → `git.push` | asked in D and C (no rule names push); `n` from C: `origin.git` has no `agent/<id>` |
| 12 | `POST /sessions/<m>/<s>/stop` | queued, woken; the node ends it, removes the worktree; the row leaves the cloud |
| 13 | `orrery attach stack-node/ --ui json -p "…"` (non-interactive, through the relay) | exit 0, `RUN_FINISHED`, the fixture's text |
| 14 | `POST /relay/ticket {machine_id}` | 200, `expires_in: 60`, absolute `attach_ws_url` |
| 15 | `POST /machines/<id>/restart` | ack `done`; the node came back as a new PID in 0.5 s and was `online` again |

## Container node: results (15 / 15 pass)

`[node] sessions = "container"`, `image = "orrery-stack:standin"` (debian bookworm + git, the contract of
the universal image), `orrery_binary` = a Linux debug build, `idle_minutes = 1`
(`ORRERY_NODE_IDLE_SECS=20` to see it in a run).

| # | Step | Result |
|---|---|---|
| 1 | `orrery machines` / `orrery sessions` | online; no session until asked |
| 2 | `POST /sessions` | 202, woken; the node took `start_session` |
| 3 | its container | `orrery-<id>` running (setup → `serve` inside → bridged) |
| 4 | the first turn | ran inside; `orrery attach stack-node/<id>` draws it through the relay |
| 5 | a file changed in the session's clone from the host | `[changes] … M README.md +2 −1` drawn in ratatui; the session's own state is not among them |
| 6 | no client, 20 s idle | container stopped (hibernated) |
| 7 | attach again, type a message | history drawn; the container resumes, `serve --resume` runs the turn |
| 8 | `POST …/stop` | the container and its network are removed |

## What broke at the boundaries, and the fix (each has a regression test)

| Found | Fix | Test |
|---|---|---|
| The heartbeat replaced a web start's row: `repo`, `agent`, `branch` lost (the node does not send them) | server: upsert keeps what the node omits; node: reports also carry `repo`, `branch` | `production::node_reports_keep_the_web_start_and_config_edits_hint_the_node`, `cloud::tests::a_session_on_a_repo_reports_it` |
| The inventory's `source` (`builtin`, a layer) was dropped by the server | `ExtensionReport.source` | same |
| A config edit in the web app waited up to 5 min to reach the node | every config write hints `config` (user layer → every machine, machine layer → that one) | same |
| `needs` took up to 30 s; nobody was pushed when nobody watched | heartbeat at once on a state change; `POST /node/notify` (`needs`, `done`, `failed`) when no client is attached | `cloud::tests::nobody_watching_a_prompt_or_an_end_is_pushed` |
| A consent ask with nobody attached was denied at once on a node | the node holds it until its deadline; a late client answers | `session::tests::a_node_with_nobody_attached_holds_the_prompt_until_its_deadline`, `node_sessions::a_new_session_reads_the_rules_written_since_the_node_started_and_holds_the_ask` |
| A key the cloud wrote after the node started never reached new sessions (rules read once at start); containers got the start-time `config.toml` too | each new session resolves the layers again; the container's config copy is refreshed per session | same `node_sessions` test |
| `permissions.shell = "ask"` (what the web app writes) failed the whole file to load; once read, `tool(...)` narrowed the offered tools to bash only | per-action keys `shell/network/commit/push/pr`, sugar for the lists, not counted as a tool list; server validates the shape | `orrery-policy` `actions::tests::*`, `permission_floor::per_action_keys_ask_without_narrowing_the_floor`, `production::permission_keys_take_the_per_action_form_or_the_lists` |
| `restart` was acknowledged as unsupported | implemented (exit 75 under systemd, else a detached copy of itself); the process's job allows breakaway for that child | `cloud::the_node_restarts_when_the_cloud_asks` |
| A repository path whose `.git` was broken gave a worktree of the repository **above** it (the harness repo) | `sessions.new` refuses a path that is not the top of its repository | `node_sessions::gap_tests::a_path_inside_another_repository_is_refused` |
| A node given fixtures from two directories mounted only the first into containers | one mount per directory | `gap_tests::fixture_directories_each_get_their_own_mount` |
| The `serve` inside wrote `.orrery/sessions.db` and the audit log into `/work`: they showed as the session's changes | its state dir is `$HOME/.orrery/state` in the container | `gap_tests::the_serve_inside_keeps_its_state_out_of_the_workspace` |
| A node with one session answered a Hello for any id with it | only a single-session `serve` does; a node refuses with `refused` | `orrery-transport` `node::tests::a_node_refuses_an_unknown_id_even_with_one_session` |
| A bad client token got an open WebSocket that closed at once | the relay checks a named token before the upgrade (401/403/503 with what to do) | `relay::relay_checks_a_header_token_before_the_upgrade` |
| cloud-init called `orrery node join` itself, with no `HOME`, and no `[node]` config | cloud-init writes `/root/.orrery/config.toml` (`sessions = "container"`, `image`), exports `HOME=/root`, pulls the image, then `curl … \| ORRERY_JOIN_ENV=/etc/orrery/join.env sh` (the install script joins and starts the node); `CLOUD_INSTALL_URL` defaults to the landing site | `production::cloud_init_runs_the_node_agents_contract`, `api::instance_create_to_ready_with_mock_provider_and_billing` |
| (asked by the other agents) | `HelloAck.machine`; `changes.pushed {branch, pr_url?}`; setup events kept per session and replayed; `/relay/ticket`; `attach_ws_url` + `/me.relay.attach_base_url`; `orrery --version --json`; `node status` exit 1 when down; `orrery-relay healthcheck`; fixture `tool-call-consent` calls `builtin.bash` | `node::node_status_exit_code_and_version_json`, `gap_tests::*`, `relay::a_relay_ticket_opens_its_session_only`, `production::relay_ticket_is_short_bound_and_reaches_no_api` |

Script lessons, fixed in `scripts/stack`: a reused `.stack/` joined a second `stack-node` (now fresh unless
`--keep`); Python's `rmtree` left git's read-only objects, and the half-removed `.git` let git find the
repository above (now removed for real, or `up` stops).

## TLS: the relay serving `wss://` itself (2026-10-13)

```powershell
$S = "harness/clients/conformance/streams"
python scripts/stack/stack.py up --tls --dir .stack-tls --cloud-port 8807 --relay-port 8809 `
  --stream $S/tool-call-consent.jsonl --stream $S/text-turn.jsonl
python scripts/stack/stack.py down --dir .stack-tls
```

`--tls` runs `orrery-relay gen-dev-cert --out <dir>/tls` (a dev CA, and a certificate for `localhost`,
`127.0.0.1`, `::1` it signed; rcgen on ring), starts the relay with `--tls-cert` / `--tls-key`, and writes
`[cloud] tls_ca = "<dir>/tls/ca.pem"` into the stack's `home/.orrery/config.toml`: the node and the CLI
trust the CA through the key (decision 0003), not a variable. Every relay URL is `https://` / `wss://`.

| Check | Result |
|---|---|
| `orrery node join https://127.0.0.1:8809` (device code approved through the API), node dials `wss://…/node` | pass: machine `online` |
| `orrery login https://…`, `orrery machines`, `orrery sessions` | pass: `attach_ws_url` is `wss://127.0.0.1:8809/client/…` |
| Two Ink clients (`NODE_EXTRA_CA_CERTS=<ca.pem>`) on one session over `wss://`; a fixture turn typed in A; `builtin.bash` consent in B, answered `y` | pass: the turn finished in both |
| Ink with the CA not trusted / with a wrong token | exits 1 with what to do (was: an empty screen, forever; fixed in `sdk-ts` and `ink`) |
| `PUT /config permissions.shell = "ask"` → hint | **fails over TLS**: `orrery-cloud`'s client does not trust the dev CA (`UnknownIssuer` in `cloud.log`); the node got the key on its next config fetch (restart). Not an issue with a public certificate |

In-process: `cargo test -p orrery-relay --test relay relay_serves_tls_itself_node_and_client_over_wss`.

## Not covered here

- The real universal image (10–15 GB), a real Hetzner server, TLS: see
  [`release-readiness.md`](release-readiness.md) "Blockers for a real instance".
- The web app against this stack: `cloud/web` `e2e/real-stack.spec.ts` (another agent).
- The TUI does not yet draw `HelloAck.machine`, `pushed`, or `orrery.session.setup` progress.
- The ratatui banner of a relayed host session names the node's workspace, not the session's worktree
  (cosmetic; decision 0046 open question).
