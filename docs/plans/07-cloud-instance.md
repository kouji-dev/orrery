# 07 · Cloud instance: a provisioned VPS running sessions in containers

## Target

The user clicks **Create instance**, picks a size, sees the monthly price, and a minute later has a
machine in their list running `orrery node`. **Run in the cloud** on New session starts a container
on it from the universal image; the repo's environment is detected, set up once and cached. The
session shows up on the TUI, the ADE, the web app and the phone like any other
([decisions 0005](../decisions/0005-instances-and-pricing.md), [0006](../decisions/0006-sessions-in-containers.md)).

## Today

Nothing. `orrery node` is plan [01](01-node.md); the relay is plan [02](02-relay.md); provisioning
was a bullet of plan [03](03-cloud.md) and moves here.

## New

- **Provisioner** in the control plane: Hetzner API (or a cheaper provider with a good API), cloud-init
  that installs `orrery`, pulls the universal image and joins the relay with a one-time token.
- **Universal image** (`cloud/image/`): Ubuntu LTS + `mise` + mainstream toolchains, built and pushed
  by CI, pre-pulled on every instance.
- **Session runner** in `orrery node`: one Docker container per session, workspace mounted, resource
  limits, sidecar services; sub-agents inside.
- **Environment detection** + `.orrery/environment.toml` + the per-repo cache layer.
- **Live file changes** from the session's workspace to attached clients, as AG-UI events.
- **Pricing**: size × monthly provider price + margin, shown before creating; billed monthly.

## Work

- [x] Provisioner: create / destroy an instance; cloud-init; join the relay; show state and price — server: `cloud/server` (Hetzner behind `CloudProvider`, one-time join token; `orrery node join --env-file` is assumed from plan 01)
- [x] Universal image: Dockerfile, CI build, version list, pre-pull on join — `cloud/image/` (Ubuntu 24.04 + mise, versions in `mise.toml`), `.github/workflows/universal-image.yml` builds and pushes `ghcr.io/kouji-dev/orrery-universal:<YYYY.MM>`; the provisioner's cloud-init pulls it on first boot. Built and smoke-tested locally 2026-10-13 (10.6 GB, every toolchain runs; `release-readiness.md` §6, entry 89); the CI push has not run
- [x] Session runner in the node: start a container per session, mount the workspace, memory/CPU/PID/disk limits — `orrery-runner` wired into `orrery node` by harness [decision 0046](../../harness/docs/decisions/0046-sessions-in-containers-changes-git-permissions.md): `[node] sessions = "container"`, `orrery serve` inside from the node's binary at `/opt/orrery`, bridged to the node's hub; hibernate after `node.idle_minutes`, resume on the next message, destroy on `sessions.end`; `orrery-cli --test node_container` passes on Docker 29 with a glibc stand-in
- [x] Detection → environment manifest; `.orrery/environment.toml` documented as config — `orrery-runner` `detect` + `manifest` (keys in its README; file over detection entry by entry, `detect = false` opts out; `propose()` writes the commented file)
- [x] Setup order: repo file → detected → agent self-heal on first run, proposing the file — a failed setup seeds the first turn with a brief (failure output + `propose()`), announced as `orrery.session.setup {phase: "self-heal"}`; the agent's write of `.orrery/environment.toml` reaches the person as an edit
- [x] Cache layer per repo + lockfile hashes; shared package caches on the instance — `docker commit` to `orrery-cache:<repo>-<lock>` after setup, reused on the next start; `/caches/*` bind-mounted read-only (see the README's open issue on installs)
- [x] Sidecar services from `environment.toml` / compose — `[[service]]` or compose `image:` services, in the session's network namespace (`127.0.0.1`), stopped and removed with it
- [x] Live file-change stream to clients; the web app and ADE show the diff as it happens — on the wire: the node watches each session's workspace and publishes `orrery.session.changes` (typed `SessionChanges`, `@getorrery/protocol`, both client stores, fixture `ui-changes.jsonl`; never on json); clients' view: one drawing in `orrery_cells::session` / `@getorrery/cells` `session` (changes block, setup block, `pushed · PR #n` read off the `git.push` / `git.pr` calls), ratatui and Ink above the input, `orrery-session-rail` "Live changes" + "Setting up" (a file opens its diff in the chat) for the web app and the ADE, the ADE's deck badge and "Open changes" into its worktree diff for a local session; `ui-changes.jsonl` extended with the pushed and empty states
- [x] Commit / push / PR only as the permissions allow — `orrery-ext-git` `commit`, `push`, `pr`; allow runs, ask goes through consent with the exact command and the key, deny names the key; a verb no rule names is asked (decision 0046 §7)
- [x] `sessions.new {repo, branch, agent, prompt}` / `sessions.end` on every control path; the node also runs the control plane's queued `start_session` / `stop_session` under the cloud's session id (decision 0046 §2)
- [x] Network: no inbound except control plane and relay; owner SSH optional (decision 0008) — server: every instance gets its own Hetzner firewall (no inbound rule; port 22 only when the owner gave SSH keys) plus `ufw` in cloud-init; owner keys (`/ssh-keys`, `PUT /instances/:id/ssh-keys`) land in `ssh_authorized_keys` with passwords off, later changes reach the firewall and the node (`/node/ssh-keys`). Request shapes checked against a mock Hetzner (wiremock); not yet run against a real project
- [x] Billing: monthly per instance, Stripe — server: `cloud/server/src/stripe.rs` (customer, a subscription per instance with a price per size, billing anchored on the 1st and prorated, cancelled on destroy and on a failed instance; card on file through Stripe Checkout in setup mode; signed webhook for the card, cancellations and failed/paid invoices; a card is required before an instance when Stripe is on). Tested against a mock Stripe (wiremock); not yet run in Stripe test mode
- [x] Per-session logs and metrics, visible in the web app — node: numbers in the heartbeat, a 500-line log ring per session answered by the `logs` node command (node events, setup output, the container `serve`'s stderr), CPU and memory from `docker stats`; control plane: `GET /api/v1/sessions/:m/:s/{metrics,logs}` and `GET /metrics` (Prometheus, `CLOUD_METRICS_TOKEN` or loopback); web app: session view → Activity, machine detail rows. Verified on the stack (host node); container CPU/memory only in unit tests so far. `release-readiness.md` §7, decisions 92–98 there
- [x] Limits research: defaults for CPU, memory, disk, time, cost; what is diagnosed automatically; isolation level — [`docs/limits.md`](../limits.md), [decision 0009](../decisions/0009-session-limits.md) (defaults and keys built; admission, retention sweep and diagnosis loop built — release-readiness §1 "Limits keys", entries 113–117; not run on an instance)

Integration pass 2026-10-13 (harness decision 0047, [`docs/stack-walkthrough.md`](../stack-walkthrough.md)):
cloud-init now writes `/root/.orrery/config.toml` (`[node] sessions = "container"`, `image`), pulls the
image and pipes the install script with `ORRERY_JOIN_ENV` (the script joins and starts the node); a
container session ran end to end through the real cloud and relay on the glibc stand-in (setup, turn,
changes drawn in ratatui, hibernate, resume, stop), and again on the real universal image (15/15, after
the runner's cache-commit fix, readiness entry 90). Not yet on a real server: see
`release-readiness.md` "Blockers for a real instance".

## Depends on

[01 · Node](01-node.md), [02 · Relay](02-relay.md), [03 · Orrery Cloud](03-cloud.md) (accounts, config
sync, decision 0007).

## Done when

- **Create instance** → a machine appears online within a few minutes, with its price.
- **Run in the cloud** on a Node repo and on a monorepo (Node + Rust): both set up with no prompt
  from the user, the second session on each starts in under 10 s from the cache.
- A fixture turn runs; the TUI, the web app and the phone all show it; consent answered from one
  settles on the others.
- The agent commits and pushes only as the permission configuration allows.
- `orrery run -p` against the instance gives the same output as locally.
- Destroying the instance stops billing and removes it from the list.
