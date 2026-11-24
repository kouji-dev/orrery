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
file database, `RELAY_TOKEN` and a random master key and metrics token; `orrery-relay --cloud … --relay-token …`; signs itself in with a magic
link read off the cloud's log (the session cookie kept as a bearer); `orrery node join <relay> --json`,
reads the device code, approves it with `POST /pair/approve`; `orrery login <relay>`, approved the same
way; `orrery node run` with the fixture streams; waits for the machine to be `online`.

## Two computers on one network

No server to rent: this computer runs the cloud and the relay, another one on the same network joins it.

```powershell
scripts/stack/up.ps1 --lan 192.168.1.20        # this computer's address on the network (ipconfig)
```

`up` then prints the three lines for the other computer:

```bash
orrery node join http://192.168.1.20:8790 --cloud http://192.168.1.20:8787 --name mac   # there: prints a code
python scripts/stack/stack.py approve <CODE>                                            # here, not there
```

Once approved, the join starts the node there and registers it to start at login (`--no-autostart` skips both;
`orrery node down --uninstall` undoes it).

and `.stack/bin/orrery… machines` here lists both. `orrery attach <machine>/<session>` then goes through the relay.

**Limits**

- **Not run across two computers yet** (written 2026-11-24). Checked that day on one computer: the option's
  refusals; `up` on loopback (the node `online`); a second home joining through the relay with `node join`, its
  code approved with `approve`, and `machines` listing both `online`. Listening on a network address was not
  run: it makes Windows ask about the firewall.
- **A network you trust only.** `--lan` makes the cloud and the relay listen on every interface, in plain
  http, with `CLOUD_DEV=1` (sign-in links in a log). Run `down` when done.
- **The firewall.** The first time, Windows asks whether the two programs may accept connections; say yes for
  private networks, or add the rule `up` prints. On macOS allow incoming connections for them.
- **`--lan` is refused** with `--container`, `--fake-cloud` and `--real-hetzner`, and for an address that is not
  this computer's. With `--tls` the development certificate names that address too: give the other computer
  `.stack/tls/ca.pem` and `[cloud] tls_ca = "<its path>"` in its `config.toml`.
- **A container as the second computer** (`harness/core/crates/orrery-cli/tests/conpty/relay_docker.py`,
  `ade_machines.py`): `up --tls --advertise orrery-relay.localhost` keeps the two servers on loopback and tells
  clients that name, which is this computer here and, in a container started with `--add-host
  orrery-relay.localhost:host-gateway`, this computer's address on the container's own network. No firewall is
  asked and nothing listens on your network.
- **The other computer needs an `orrery` of this version.** The released one may be older than this checkout:
  build it there (`cargo build -p orrery-cli`) when a command is refused.
- **The stack's own node never starts at login**: `up` sets `ORRERY_NO_AUTOSTART=1` for everything it runs.
  Before 2026-11-24 its `node join` left a logon task for the stack's home on the person's account, and `up`
  then failed on "a node is already running".
- **Approval is by this script** (`approve <CODE>`), as the web app's Approve does; the web app
  (`pnpm -C cloud/web dev:stack`) is not needed.
- **The ADE (`orrery --ade`) does not use the relay**: it reaches another computer over SSH
  (`orrery machine add`). This is for `orrery machines`, `orrery sessions` and `orrery attach`.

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

## Instance join on Ubuntu (2026-10-13)

A cloud instance's join path booted for real: the user data `orrery_cloud::provider::cloud_init`
renders, run by **cloud-init itself** (its systemd units at boot, NoCloud seed) on an Ubuntu 24.04
systemd container, installing a static musl `orrery` with `landing/install.sh` from a local fake
release, joining the stack's cloud with a one-time token.

```bash
# 1. The stack (cloud 8867, relay 8869), then a one-time instance join: an `instances` row in
#    state `installing` holding the token's sha256, as `POST /instances` writes it (no provider),
#    and the user data rendered by the template (an ignored test in cloud/server/tests/production.rs).
python scripts/stack/stack.py up --dir .stack-ubu --cloud-port 8867 --relay-port 8869 --no-build
python scripts/stack/stack.py instance --dir .stack-ubu --size cx22 \
  --install-url http://host.docker.internal:8871/install.sh --image alpine:3.20
#    -> .stack-ubu/instance/{params.json,join.env,user-data}; URLs use host.docker.internal
#       (a container reaches the host's 127.0.0.1 listeners through it on Docker Desktop)

# 2. A Linux build and a fake release (manifest + archive + install.sh whose LATEST_URL points at it;
#    that one line is the only difference from landing/install.sh)
docker build -f cloud/deploy/relay/Dockerfile --target bin \
  --build-arg PACKAGES="-p orrery-relay -p orrery-cli" --output type=local,dest=out .
#    tar.gz of orrery + orrery-relay named orrery-0.0.0-test-x86_64-unknown-linux-musl.tar.gz in rel/
node harness/install/make-manifest.mjs --version 0.0.0-test --dir rel \
  --base-url http://host.docker.internal:8871 --allow-missing
sed 's#^LATEST_URL=.*#LATEST_URL="http://host.docker.internal:8871/harness-latest.json"#' \
  landing/install.sh > rel/install.sh
(cd rel && python -m http.server 8871 --bind 127.0.0.1) &

# 3. Ubuntu 24.04 with systemd and cloud-init (FROM jrei/systemd-ubuntu:24.04, apt install cloud-init,
#    datasource_list: [ NoCloud, None ]), the seed mounted where NoCloud reads it:
#    seed/user-data (the rendered file) and seed/meta-data (`instance-id: <instance id>`)
docker run -d --privileged --cgroupns=host --tmpfs /run --tmpfs /run/lock \
  -v /sys/fs/cgroup:/sys/fs/cgroup:rw -v "$PWD/seed:/var/lib/cloud/seed/nocloud:ro" \
  --label orrery-stack-test=1 --name orrery-ubu-test orrery-ubu-cloudinit:24.04
docker exec orrery-ubu-test cloud-init status --wait --long
```

| Check | Result |
|---|---|
| cloud-init | `status: done`, `errors: []`, datasource `NoCloud`; only warnings: SSH host keys (no `openssh-server` in the image) |
| `packages`, ufw, Docker | `docker.io` 29.1.3 installed, `ufw` deny incoming / enabled, `dockerd` up (privileged container), `docker pull alpine:3.20` done (stand-in for the universal image) |
| `install.sh` | read the manifest, downloaded, sha256 checked, installed `/usr/local/bin/orrery`, `joined as machine …`, `node up · pid …` · `a system unit, /etc/systemd/system/orrery-node.service` |
| `/root/.orrery/config.toml` | `0600`, `[node] sessions = "container"`, `image`, `max_sessions = 2`, `reserve_memory = "1g"`, `idle_minutes = 15`, `retain_days = 14`, `[budget]` (cx22 row, decision 0009) |
| Join file | `/etc/orrery/` empty: shredded after the join; the token posted again → `401 this join token is unknown or was already used` |
| Instance on the cloud | `installing → joining → ready` ("the node is online"); `orrery machines` on the host: `stack-instance online linux` |
| `systemctl` | `orrery-node` enabled + active; `systemctl restart` → new PID, active; `kill -9` the main PID → `NRestarts=1`, active again |
| Reboot (`docker restart`) | systemd brings the node back at boot (`MainPID` new, relay dialled), cloud-init does not re-run `runcmd` (same instance id); online on the host again |

Nothing broke: no change to `install.sh`, `install.ps1` or the template. Not covered: a session on the
instance (container sessions need the universal image and a repository; the join path is what this
checks), a real VM kernel (the container shares Docker Desktop's), Hetzner's own image and network.

## Session bridges walled off (2026-10-13)

The `DOCKER-USER`/`INPUT` rules cloud-init writes (`/etc/orrery/docker-user.sh` +
`orrery-docker-user.service`, `docs/security.md` §2.5), run by **cloud-init itself** on the same
Ubuntu 24.04 systemd image as "Instance join on Ubuntu", then probed from session-shaped bridges.
No stack: the join is not what this checks.

```bash
# 1. User data from the template (the ignored tool test), minus the install/join line
ORRERY_CLOUD_INIT_PARAMS=fw/params.json cargo test -p orrery-cloud --test production   cloud_init_user_data_for_a_local_boot -- --ignored      # image alpine:3.20, size cx22
grep -v 'curl -fsSL' fw/user-data > fw/seed/user-data; echo 'instance-id: i-fwtest' > fw/seed/meta-data
docker run -d --privileged --cgroupns=host --tmpfs /run --tmpfs /run/lock   -v /sys/fs/cgroup:/sys/fs/cgroup:rw -v "$PWD/fw/seed:/var/lib/cloud/seed/nocloud:ro"   --label orrery-stack-test=1 --name orrery-fw-test orrery-ubu-cloudinit:24.04
docker exec orrery-fw-test cloud-init status --wait --long
# 2. Inside: Docker's storage on tmpfs (overlay on Docker Desktop's overlay fails: "invalid argument"),
#    which restarts docker and so reruns the unit
systemctl stop docker docker.socket containerd
mount -t tmpfs -o size=2g tmpfs /var/lib/containerd; mount -t tmpfs -o size=2g tmpfs /var/lib/docker
systemctl start containerd docker
# 3. Fixtures: a metadata stand-in OFF the host (a netns behind a veth, so the traffic is forwarded
#    as on a VM), an open host port (as 22 is with owner keys), two session bridges and a plain one
ip netns add meta; ip link add vm0 type veth peer name vm1; ip link set vm1 netns meta
ip addr add 169.254.169.1/24 dev vm0; ip link set vm0 up
ip -n meta addr add 169.254.169.254/24 dev vm1; ip -n meta link set vm1 up
ip netns exec meta python3 -m http.server 80 --bind 169.254.169.254 &   # serves "user-data-secret"
python3 -m http.server 8080 & ufw allow 8080/tcp
docker network create -o com.docker.network.bridge.name=orr-0000000001 orrery-s1
docker network create -o com.docker.network.bridge.name=orr-0000000002 orrery-s2
docker network create plain
docker run -d --name s2 --network orrery-s2 -p 127.0.0.1:18080:8080 alpine:3.20   sh -c 'while true; do printf "HTTP/1.0 200 OK

ok
" | nc -l -p 8080; done'
# 4. The probe (curl -m 2 from an alpine container), on each network
docker run --rm --network orrery-s1 -v /tmp/probe.sh:/probe.sh:ro alpine:3.20 sh /probe.sh <s2 ip>
```

| From | metadata `169.254.169.254` | host eth0 `:8080` | own gateway | `docker0` | other session | `https://example.com`, `apk add` |
|---|---|---|---|---|---|---|
| `plain` (`br-…`, control) | reached (200) | reached | reached | reached | refused (Docker's isolation) | 200 |
| `orrery-s1` (`orr-…`) | **refused** | **refused** | **refused** | **refused** | **refused** | 200 |

| Check | Result |
|---|---|
| cloud-init | `status: done`, `errors: []`; Docker 29.1.3; `orrery-docker-user` enabled + active |
| Rule order | `INPUT` rule 1 `-i orr+ -j ORRERY-IN` (ufw's jumps after it), `FORWARD` rule 1 `DOCKER-USER`, its rule 1 `-i orr+ -j ORRERY-FWD`; `ip6tables` `INPUT` the same |
| Idempotent | script run twice, `systemctl restart docker`, `ufw reload`, `ufw disable` + `enable`, a reboot (`docker restart`): one jump each, chains of 4 and 3 rules, still first |
| Published port | the host reaches `s2` through `127.0.0.1:18080` (200): replies pass `ORRERY-IN` |
| Runner | the Docker lifecycle test (`ORRERY_RUNNER_DOCKER=1`) sees `com.docker.network.bridge.name = orr-…` on a real session's network |

Not covered: Hetzner's real metadata service and private network, a real VM kernel (the rules
ran in Docker Desktop's), the runner on the instance (bridges here were made by hand with the
same option).

## Diagnosis: decision 0009's rules on a live container session (2026-10-13)

```powershell
python scripts/stack/stack.py up --container --dir .stack-diag --cloud-port 8887 --relay-port 8889 `
  --linux-bin .stack-ade2/linux/orrery --idle-minutes 30
python scripts/stack/walkthrough.py diagnosis --dir .stack-diag     # --rule oom|pids|disk|stall|provider|crash|consent
python scripts/stack/stack.py down --dir .stack-diag
```

Each rule restarts the node with its keys (`stack.py --set section.key=value`, rewritten per rule) and
fixture streams (`scripts/stack/streams/diag-*.jsonl`; the stall uses the conformance
`never-ends.jsonl`), knobs `ORRERY_NODE_STATS_SECS=3`, `ORRERY_NODE_DISK_SECS=5` (`--node-env`), starts a
session from the API, provokes the rule, and looks for the line where a person sees it: `orrery attach
stack-node/<id> --json` (live, or a later attach), the web app's Activity (`GET /sessions/<m>/<s>/logs`),
and the push (`POST /node/notify` in `cloud.log`, `push` lines in `node.log`). **all checks pass** (67 checks in the first run; 58 check lines in the rerun after container hardening, commit 90b4b01 — the count varies with the optional lines a rule prints) after the
fixes below (the first run: 4 of 7 rules failed).

| Rule | Provoked by | Seen live | Fix it needed |
|---|---|---|---|
| Out of memory | `session.memory = "256m"`; `perl` builds a 1 GiB string | pass: `killed: out of memory (limit 0.25 GiB)` drawn mid-tool; `perl` exits 137, the tool goes on, the next pass runs, `RUN_FINISHED`; Activity line; container keeps running | the counters' baseline was the first stats tick after ready: an OOM in a turn that started at once *was* the baseline, never said → read at ready |
| PIDs exhausted | `session.pids = 128`; `bash` forks 300 `sleep 4` | pass: `process limit reached (128)` drawn, the turn goes on, Activity; PIDs back under 64 after | (1) zombies: the container's PID 1 was `sleep infinity`, orphans never reaped, `pids.current` stuck at 128 for good → Docker's init (`--init`); (2) every failed `docker exec` into the full container left a stuck process holding a PID → no exec at the limit, read from Docker's `pids_stats` instead (and said from them); (3) said twice in 5 s while the storm hovered → said again only after it fell below ¾ |
| Disk share over 100 % | `session.disk = "100m"`; `dd` 200 MiB to `/work/big.bin`, then `sleep 120` | pass: `disk share used up: 0.20 GiB of 0.10 GiB … biggest: big.bin 200M` drawn; the tool stopped and the turn ended in 8 s; notify; Activity | — |
| Hung turn | `session.stall_minutes = 1`; `never-ends.jsonl` (a 1 h pause after the first delta) | pass: the line at 60 s, the run cancelled (62 s), container and session stay; notify; Activity | the line was said and the run **never cancelled**: the `run` lock taken in the `if let` lived through the block and `act` locked it again — the stats loop deadlocked on itself |
| Provider 401 | `diag-auth.jsonl`: `{"error":{"code":"auth","message":"Incorrect API key provided"}}` (OpenAI's words) | pass: `RUN_ERROR`, `provider key refused (…)` (a later attach and Activity); notify; not failed | the message carried none of the matched words and counted as a run failure → known by the `RUN_ERROR` code (`turn:auth`) |
| Crash loop | `kill -9` the `serve` inside (by PID, in the session's container), a message, `kill -9` again | pass: a warning line, the message restarts it and its turn runs; second exit: `the session failed: it stopped 2 times within 5 minutes`, container kept **stopped**, notify, the node lists it `failed`, a later attach draws the line | (1) the container kept running: `Fail` stopped it only if the phase was not already `hibernated`, which an unplanned exit sets; (2) the session read `done` (the last run) everywhere → `Hub::mark_failed` |
| Three expired consents | `permissions.shell = "ask"`; three `rm -rf target` asks in one turn, nobody attached (60 s each) | pass: hibernated after the third; `waiting for you: 3 questions expired unanswered`; pushes: the first ask's `needs`, none for asks 2 and 3, one for the diagnosis | only timing kept asks 2 and 3 from pushing (a model's next pass would) → after an expiry the heartbeat's `needs` is held until the person is back; and one push per session per 10 s whichever path asks (a crash loop pushed `failed` twice) |

Found on the way: `orrery attach <machine>/<session> -p …` on a session with history stopped at the
replayed `RUN_FINISHED` of an earlier turn, before its own ran, and a turn ending in `RUN_ERROR` never
ended the watch. With a turn submitted, replayed ends no longer count, and a run error ends it
(`cmd::attach::the_run_watched_is_past_the_history`; `serve`'s "re-attach replays the turn" kept).

Regression tests: `cargo test -p orrery-cli --bin orrery cmd::node_limits` (`a_full_process_table_is_said_from_dockers_count_once`, the provider code in `provider_refusals_…`), `one_push_per_session_and_none_per_prompt_after_an_expiry`, `cmd::attach`; `cargo test -p orrery-runner --lib a_session_container_reaps_orphans_under_its_limits a_container_at_its_process_limit_is_read_from_the_stats`; `cargo test -p orrery-transport --lib a_session_failed_outside_a_run_reads_failed_until_one_starts`. The baseline and the deadlock live in the node's async loop; `walkthrough.py diagnosis` is their test. Not covered: the instance-disk steps (15 / 10 / 5 %), three failed runs (429/5xx), setup failed twice, the OOM of `serve` itself (restart once); the web app's screen (checked through its API).

## Vault, key rotation and drain (2026-10-13, host only)

No Docker needed: the host stack, then one scenario.

```powershell
python scripts/stack/stack.py up --dir .stack-vault --cloud-port 8947 --relay-port 8949
python scripts/stack/walkthrough.py vault --dir .stack-vault
python scripts/stack/stack.py down --dir .stack-vault
```

`up` now gives the cloud a random `CLOUD_MASTER_KEY` and `CLOUD_METRICS_TOKEN` (in `state.json`);
the scenario restarts the cloud with them (`Stack.start_cloud()`, `cloud_cmd()`). 26 / 26 pass
(the first run's one failure was the check itself: `config explain` redacts, as it should).

| Step | What was seen |
|---|---|
| Secret through the vault | `PUT /config` a fixture provider with `apiKey` marked secret → masked in `GET /config` → the hint → `apiKey = "<value>"` in the node's `~/.orrery/config.toml` in 0.1 s → `/config/deliveries` lists the key, no value |
| At rest | the row: `secret=1`, `value NULL`, 41 bytes ciphertext; the plaintext in none of `orrery-cloud.db`, `-wal` (raw bytes), nor `cloud.log` / `relay.log` / `node.log` |
| On the node | `orrery --json config explain providers.vault.apiKey`: in force from the user layer's file, value `••••`; a session ran its fixture turn |
| Drain | a 6 s `/dev/slow` in flight; `POST /admin/drain` 403 without the token, 202 with it → `/readyz` 503 `draining` → after the 2 s grace a new connection is refused, the slow request still running → it answers 200 → the process gone 6 s after the drain, `orrery-cloud stopped: drained` |
| Rotate | `rotate-key` (cloud stopped): `re-wrapped 1 data keys`; data keys changed, sealed values identical |
| Old key | start with it: exit 1, `CLOUD_MASTER_KEY does not open 1 of the vault's 1 data keys …`, no row changed; `rotate-key` from the old key again: refused, nothing changed |
| New key | `/readyz` 200; a plain-key change → the node's next delivery opened the old sealed value; a new secret value delivered in 1.1 s |

Fixed on the way: a server started with the wrong master key used to run and fail every vault read
(now refused at start, decision 166); the cloud had no bound on its drain and no Windows signal but
Ctrl-C (decision 165). Regression tests: `cargo test -p orrery-cloud --test production -- drain rotate_key`.

## Instance rehearsal on WSL (2026-10-13, no Docker Desktop)

Docker Desktop's engine was hung (readiness entry 158), so the three checks it blocked ran with a
**throwaway WSL2 distro** standing in for Hetzner: `orrery-rehearsal`, imported from Ubuntu's own
24.04 WSL rootfs (`cloud-images.ubuntu.com/wsl/releases/24.04/current`, SHA256SUMS checked), systemd
on, `docker.io`, `socat`, `apt-cacher-ng`, `systemd-container` from apt; unregistered afterwards.

**Why the server is not the distro itself:** every WSL2 distro shares **one network namespace**
(the user's `Ubuntu` showed the same `net:[4026531840]` and `eth0` address). cloud-init's
`ufw default deny incoming`, Docker's rules and the bridge wall would have landed in every distro on
the machine. So each fake Hetzner server is a **systemd-nspawn machine inside the distro**, in its own
network namespace behind a veth: systemd as PID 1, cloud-init at boot from a NoCloud seed, from
**Ubuntu's noble cloud image** (`ubuntu-24.04-server-cloudimg-amd64-root.tar.xz`, SHA256SUMS
checked) — the same image family Hetzner boots. In the shared namespace only a dummy `rh0`
(the gateway) and one `ve-fake-<id>` per running server ever existed; `iptables-save` there stayed
empty throughout, and both links were gone at the end. The distro's own builder `dockerd` runs with
`iptables: false, bridge: none` and builds with `--network host`.

```text
Windows host                      throwaway distro (shared netns)          nspawn machine (own netns)
orrery-cloud 127.0.0.1:8927  <--  socat 10.77.255.1:8927 -> python.exe  <-- node, curl, docker pull
orrery-relay 127.0.0.1:8929  <--  socat 10.77.255.1:8929   (WSL interop,     (default route via
stripe-mock  127.0.0.1:12121      wsl_forward.py)                             its veth's .1)
fake Hetzner 127.0.0.1:8933  -->  wsl.exe … fakehz.sh create|power|delete
                                  registry :5055, release https :8871 (gateway CA trusted by
                                  the image), apt cache :3142, all on 10.77.255.1 only
```

Nothing on Windows listens beyond 127.0.0.1 (no firewall rule or prompt): the distro reaches the
cloud and the relay through `socat … EXEC:python.exe wsl_forward.py` per connection (WSL interop).
`install.sh` takes plain http only from loopback, so the gateway serves the release over **https**
with a dev CA the server image trusts (as the landing site would). stripe-mock is its own Windows
build (v0.206.0, checksums checked), because Docker Desktop still held port 12111.

```powershell
wsl --import orrery-rehearsal <scratch>\wsl\orrery-rehearsal ubuntu-noble-wsl-amd64-wsl.rootfs.tar.gz --version 2
# inside, as root: apt install docker.io socat apt-cacher-ng systemd-container (builder dockerd:
# /etc/docker/daemon.json {"iptables": false, "ip6tables": false, "bridge": "none"} BEFORE install)
# a static musl orrery: built inside the distro (rustup 1.95 + musl-tools, a copy of the tree, 11 min)
python scripts/stack/stack.py up --fake-cloud --fake-boot wsl:orrery-rehearsal --dir .stack-prov `
  --cloud-port 8927 --relay-port 8929 --stripe-port 12121
python scripts/stack/walkthrough.py instance --dir .stack-prov --linux-bin <musl orrery> --stripe-mock <stripe-mock.exe>
python scripts/stack/stack.py down --dir .stack-prov        # then up again: the scenario closes the account
python scripts/stack/walkthrough.py container --on-instance --dir .stack-prov --linux-bin … --stripe-mock …
python scripts/stack/stack.py down --dir .stack-prov; wsl --unregister orrery-rehearsal
```

`FAKE_HETZNER_BOOT=wsl:<distro>` (set by `--fake-boot`) is the new backend of `src/fake_hetzner.rs`;
the work inside the distro is `cloud/server/src/fake_hetzner_wsl.sh` (`prepare`, `create`, `power`,
`state`, `delete`, `exec`, `gateway`). A create copies the template, writes the seed (user data,
meta-data, a static `network-config` — Hetzner's metadata gives the network), boots the machine
with every capability, the keyring/bpf syscalls and no user namespace (Docker inside); power
actions and deletes answer at once and finish after, as Hetzner's actions do.

**Provisioning (`walkthrough.py instance`): 48 / 48 pass** (first run 47 / 48: the check itself, see below).

| Step | Seen |
|---|---|
| Billing | sizes say a card is required; `POST /instances` 402 `card_required`; Checkout from stripe-mock; the signed `payment_method.attached` → card `visa 4242` |
| Create | 202 `creating` with its stripe-mock subscription before any server; steps `creating → installing → joining → ready` in **53 s** (cloud-init's `package_update`, `docker.io` + `ufw` through the cache, the image pull, `install.sh` over https, join, shred); firewall with no inbound rule applied (decision 0008) |
| On the server | `cloud-init status`: done; `orrery-node` and `orrery-docker-user` active; `orrery machines`: `prov-1 online` |
| Vault | a fixture provider's `apiKey` marked secret: masked in `GET /config`, in the instance's `/root/.orrery/config.toml` (0600 root) in 0.4 s, listed by `/config/deliveries` without a value; a second provider (`spare`) with its own secret delivered too |
| Session | `POST /sessions` on prov-1 woken through the relay; its container from the registry; `orrery attach prov-1/<id> --json` through the relay: the fixture turn, `RUN_FINISHED`; H2 below; the secret in neither `relay.log` nor `cloud.log`; stop removes the container |
| Power | power-off: `off`, the machine stopped with its disk kept, the machine `offline`; power-on: `ready`, the node back `online` by itself (systemd at boot; cloud-init did not re-run) |
| Destroy | `DELETE /instances/:id` → `DELETE /servers` 200 and `DELETE /firewalls` 204 once detached; the machine and its disk gone; the billing line ended, stripe-mock took the cancel |
| Account closure | prov-2 created; `DELETE /account` while it is `creating`: **409 `instance_creating`**, nothing changed; once `ready`: closed, 1 instance destroyed, 1 subscription cancelled, no failure; the fake saw both deletes; `GET /me` 401 |

**Container walkthrough on an instance node (`walkthrough.py container --on-instance`): 34 / 34 pass**
— the 15 container checks, 5 H2 checks and 14 setup lines. The node is the instance's own
(`ctr-1`, created through the API), given `ORRERY_NODE_IDLE_SECS=20` by a systemd drop-in (the knob
`stack.py --idle-secs` gives a local node); sessions on the stand-in image from the registry.
Machines, start through the relay, container up, first turn, ratatui attach, `README.md` drawn as a
change (the session's own state not), hibernation after 20 s idle, history on attach, a message
resumes it and the turn runs, stop removes the container.

**H2 (secret scoping) on a live session, both runs:** the session's `~/.orrery/config.toml` holds
`default = "rehearsal"` and `apiKey = "$ORRERY_KEY_…"`, no key value and no `spare` table; the key
is in the `serve` process's environment only (`ORRERY_KEY_PROVIDERS_REHEARSAL`, one variable), not
in `docker inspect`'s container environment, and neither secret is in any file of the container
(`grep -r /`).

Fixed on the way: the instance check read the states from 2 s polls and missed a 1 s `joining`; it
now reads the instance's recorded steps. `stack.py down` no longer hangs on a hung Docker engine
(each call bounded) and skips Docker when the stack never used it. Tests: `cargo test -p orrery-cloud
--lib fake_hetzner` (backend parsing, UTF-16 `wsl.exe` errors, the script's commands and isolation,
a failed WSL boot leaves the server `off` with its seed written), `--test production fake_hetzner`.

Not covered: a real VM kernel (the machine shares WSL's 6.6 kernel), Hetzner's own image build,
metadata service and network, a real Stripe account (stripe-mock keeps no state), the real
universal image (the stand-in), the compose drills (rotation, upgrade: they need Docker Compose).

## Upgrade and RELAY_TOKEN drill on host binaries (2026-10-13, no Docker)

The compose drills could not run (Docker hung, readiness entry 158), so these run the binaries
themselves, the way a systemd self-host does: one database file, one set of variables, binaries
swapped in place.

```powershell
git worktree add <scratch>/old 50b8694          # before migrations 0004-0007
cd <scratch>/old; $env:CARGO_TARGET_DIR = "<short path>"; cargo build -p orrery-cli -p orrery-relay -p orrery-cloud
cd <repo>; cargo build -p orrery-cli -p orrery-relay -p orrery-cloud
python scripts/stack/drill.py --old-bin <short path>/debug --dir .stack-drill
python scripts/stack/stack.py down --dir .stack-drill; git worktree remove <scratch>/old
```

Keep both the target and the stack directory short: a deep scratchpad path broke `blake3`'s MASM
build (`line too long`) and the node's `git worktree add` (`'$GIT_DIR' too big`; HEAD's node names
the long path in its error). 45 / 45 pass. Since readiness entry 170 the upgrade step also
restarts the HEAD node once more and checks that its host session comes back `hibernated` on the
node and in the cloud, resumes through the relay with its turn replayed, and runs a new message:
54 / 54 pass.

| Step | What was seen |
|---|---|
| Old stack | cloud, relay, node from `50b8694`; `_migrations` 0001–0003; a session's fixture turn `done`; a vault secret delivered decrypted to the node |
| Cloud + relay to HEAD | both stopped by PID, the node left running; HEAD's binaries on the same database and variables: 0004–0007 applied at start, `/readyz` 200, the old web session still good (`/me` 200) |
| Old node | back online 1.2 s after the start with the same pid and token: no join, one machine, one live node token (0004 revoked nothing); no pre-nonce sign-in happened (it never signs in again while its token works) |
| Old session | listed by `GET /sessions` and the old terminal's `orrery sessions`; `orrery attach stack-node/<id> --json` replays it (12 events) from the old CLI and from HEAD's CLI on the same login |
| After the cloud upgrade | a key set in the web app reached the node by the hint, the delivery listing the secret, the decrypted value in its `config.toml`; a new session's turn ran on the old node |
| Node to HEAD | `orrery node down` (old binary), swap, `orrery node up` (HEAD): online in 0.7 s, no join, still one node token; the hint and a new session's turn work. The old session **ended** with `node down` and left the cloud's list: a node restart does not restore host sessions (HEAD → HEAD does the same) |
| `RELAY_TOKEN` | a new token in both, both restarted: the node back in 1.1 s (presence through the new token), the hint delivers; the old token is `401` on the relay's `/hint` and `/revoke` and on the cloud's `/api/v1/relay/verify`; the new one sends a hint |
| Backup → restore | SQLite's online backup of the live database while the server runs: `integrity_check` ok; copied into a fresh directory, HEAD's cloud started on it: `/readyz` 200, `/me` 200, the machine online, the terminal's `orrery machines` works, the secret decrypts and is delivered on the next hint, a session's turn runs |
| Logs | the secret is in none of `cloud.log`, `relay.log`, `node.log` |

Runbook changes (`docs/operations.md`): the relay restart in a rotation drops sockets (it said
nodes stay connected) and a step checks the old token is refused; host-install backup and restore
commands; a machine's upgrade ends its host sessions. Not covered: the compose form of these drills,
a breaking wire change, a rollback to the old binaries over a migrated database (migrations only add;
the runbook's rollback is the backup).

## Instance on the real Hetzner (`--real-hetzner`, go-live B3)

The instance scenario against `api.hetzner.cloud`, for the owner's one real run (readiness entry 172).
The stack's cloud gets the real token and public URLs; billing stays on stripe-mock.

```bash
export HETZNER_TOKEN=…        # read from the environment only, never printed or written
python scripts/stack/stack.py up --real-hetzner --dir .stack-hz \
  --public-url https://<cloud-name> --public-relay-url wss://<relay-name>      # default relay: <public-url>/relay
python scripts/stack/walkthrough.py instance --real-hetzner --dir .stack-hz \
  --repo-url https://gist.github.com/<id>.git --stripe-mock <stripe-mock.exe> --yes-spend [--size cx23 --region fsn1]
python scripts/stack/walkthrough.py instance --real-hetzner --dir .stack-hz --cleanup <run id>   # only if the run died
python scripts/stack/stack.py down --dir .stack-hz
```

| Guard | Refuses when |
|---|---|
| `up` | no `HETZNER_TOKEN`; a URL not https/wss, a loopback/private/link-local/CGNAT address, a `.local`/`.internal` name, a name that does not resolve or resolves to such an address; the public names do not answer as this stack (`/healthz`, `/info`) |
| availability | the size's `server_type` is missing, deprecated, or in no datacenter's `available` list for the region (`/v1/server_types`, `/v1/datacenters`): the message lists orderable types at least as large, with prices, and the `CLOUD_SIZES` fix |
| cost | always printed (monthly and hourly gross, two servers one after the other); nothing is created without `--yes-spend` |

Every server and firewall is labelled `orrery-walkthrough=<run id>` the moment it exists and recorded in
`<dir>/walkthrough-runs/<run id>.json`; the end of the run (pass, fail or Ctrl-C) deletes everything
labelled or recorded and checks Hetzner returns 404 for each. The VM has no inbound port, so the
checks the fake path makes inside the server are made through the cloud, the relay and the Hetzner API:
ready (recorded steps), type/region and the firewall's empty rules from the API, `orrery machines`
online, the vault secret masked and its audited delivery, a session cloned from `--repo-url` (a public
repo or gist with `text-turn.jsonl` at its root, read as `/work/text-turn.jsonl`) with its fixture turn
through the relay, power off/on, destroy, account closure with a second instance ready.

**Dry run, no token (2026-10-13): 15 / 15 pass, on the host stack, no Docker.**

```bash
python scripts/stack/stack.py up --real-hetzner --dry-run --public-url https://example.com --dir <short dir> --cloud-port 8947 --relay-port 8949
python scripts/stack/walkthrough.py instance --real-hetzner --dry-run --dir <short dir>              # refused: no --yes-spend
python scripts/stack/walkthrough.py instance --real-hetzner --dry-run --yes-spend --dir <short dir>
```

The cloud runs the fake Hetzner with no boot backend (a server is `running` at once, nothing joins);
the walkthrough's own client talks to a stdlib stand-in in front of the fake for the routes the fake
does not serve (catalogue, lists by name or label, label `PUT`); its catalogue is the cloud's size
table plus a deprecated `cx22` and an orderable `cpx32`. Seen: six URL refusals (loopback, localhost,
10/8, 192.168/16, `host.docker.internal`, the stack's own URL); `cx22` refused as deprecated naming
`cpx32`; an unknown region refused; the cost printed and, without `--yes-spend`, no call reached the
fake; with it: create → server and firewall labelled, `cx23` in fsn1, firewall with no inbound rule
applied; the sweep deleted both by label; `DELETE /instances/:id` afterwards still `destroyed`; the
final check found nothing. `--cleanup` from a fresh process deleted a server and firewall left behind on
purpose (found through the run's record). Refusals of `stack.py up` checked too: no token, no
`--public-url`, a loopback cloud URL, a private relay URL.

Not covered by the dry run: the real API's labels, pagination and errors, a real boot, the session on
the universal image — the owner's run.

## Not covered here

- The real universal image (10–15 GB), a real Hetzner server, TLS: see
  [`release-readiness.md`](release-readiness.md) "Blockers for a real instance".
- The web app against this stack: `cloud/web` `e2e/real-stack.spec.ts` (another agent).
- The TUI does not yet draw `HelloAck.machine`, `pushed`, or `orrery.session.setup` progress.
- The ratatui banner of a relayed host session names the node's workspace, not the session's worktree
  (cosmetic; decision 0046 open question).
