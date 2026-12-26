# Operations

How to run the platform: deploy Orrery Cloud and a relay, rotate secrets, back up and restore,
upgrade, watch, and respond to an incident. The step-by-step runbooks stay next to what they run —
[`cloud/README.md`](../cloud/README.md) (the cloud's one image) and
[`cloud/deploy/relay/README.md`](../cloud/deploy/relay/README.md) (a relay on its own); this page is
the overview and the procedures that span both. Threats and mitigations: [`security.md`](security.md).

## 1 · What runs where

| Piece | Artifact | Built by | Runs |
|---|---|---|---|
| Control plane + web app + relay | `ghcr.io/kouji-dev/orrery-cloud` (one image) | `.github/workflows/cloud.yml` on main | `cloud/docker-compose.yml`: `cloud`, `relay`, `caddy`, `backup` |
| Relay alone (optional) | `ghcr.io/kouji-dev/orrery-relay:<version>` | `.github/workflows/relay.yml` on `harness-v*` | `cloud/deploy/relay/compose.yml` or `orrery-relay.service` |
| `orrery` CLI + `orrery-relay` binaries | `kouji-dev/orrery-releases` release `harness-vX.Y.Z` | `.github/workflows/harness-release.yml` on `harness-v*` | every machine and instance, via `landing/install.sh` / `install.ps1` |
| Universal session image | `ghcr.io/kouji-dev/orrery-universal:<YYYY.MM>` | `.github/workflows/universal-image.yml` | pulled by every instance |
| ADE | `kouji-dev/orrery-releases` release `vX.Y.Z` | `.github/workflows/release.yml` | desktops |

Install URLs: `https://getorrery.dev/install.sh` and `/install.ps1` (the landing site);
`https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/harness-latest.json` (latest
manifest); `…/releases/download/harness-vX.Y.Z/harness-latest.json` (one version).

## 2 · Deploy

**Orrery Cloud (one image).** Follow `cloud/README.md` "On a server": a VPS with Docker, DNS for
`CLOUD_DOMAIN`, ports 80 + 443, `cloud/.env` from `.env.example` (`CLOUD_MASTER_KEY` and
`RELAY_TOKEN` from `openssl rand -base64 32` each), `docker compose -f cloud/docker-compose.yml up -d`,
then `curl https://<domain>/readyz` and `curl https://<domain>/relay/info`. The relay is under
`/relay`: machines join and terminals sign in with `https://<domain>/relay`. A test deployment
without a public name (`CLOUD_TLS=internal`, other ports, clients trusting Caddy's root through
`[cloud] tls_ca`) is in the README, "A test deployment"; it was run end to end on 2026-10-13. Set `CLOUD_INSTALL_URL=https://getorrery.dev/install.sh`
(the default, `<base>/install.sh`, is the cloud's own origin, which serves the web app there).

**A relay of its own.** Follow `cloud/deploy/relay/README.md`: DNS for the relay, only 443 open,
`.env` with `CLOUD_URL` and the cloud's `RELAY_TOKEN`, `docker compose up -d`, then point the cloud
at it (`CLOUD_RELAY_URL=wss://<relay>`, `CLOUD_RELAY_HTTP_URL=https://<relay>`).

**A machine.** `curl -fsSL https://getorrery.dev/install.sh | sh`, then
`orrery node join https://<relay>` (device code) and `orrery node up --install`. In one line:
`curl -fsSL https://getorrery.dev/install.sh | ORRERY_RELAY=https://<relay> sh`.

**A cloud instance.** Cloud-init installs and joins. With the install script it needs one line
(the join file is shredded by the script after a successful join):

```yaml
runcmd:
  - curl -fsSL https://getorrery.dev/install.sh | ORRERY_JOIN_ENV=/etc/orrery/join.env sh
```

## 3 · Releases

```bash
pnpm release:harness patch            # or: release (next minor); --dry-run prints the version
```

Stamps `orrery-cli` and `orrery-relay` to one version, commits, tags `harness-vX.Y.Z`, pushes. The
tag runs `harness-release.yml` (four targets, `SHA256SUMS`, `harness-latest.json`, release in
`orrery-releases`, never marked latest — that is the desktop app's), `relay.yml` (multi-arch image), and, in
parallel, `release-crates.yml` (the SDK crates on crates.io) and `release-npm.yml` (`@getorrery/*` on
npm, a check that every package resolves, then the orrery-ade bump pull request). The desktop app's
`pnpm release` and its `v*` tags are separate and untouched. Each of the three runs by hand for an
existing tag: dispatch `Harness release`, `Release crates` or `Release npm` with the tag; `publish`
off is a dry run. A failed npm or crates.io publish never holds the binaries back, and re-running
publishes only what is missing.

Secrets: `ORRERY_GH_TOKEN` (write to `kouji-dev/orrery-releases`, same as the desktop app release);
`GITHUB_TOKEN` (packages: write) for ghcr.io.

**Pull a bad release.** Point `harness-latest.json` on `orrery-releases` main back at the previous
version (`git revert` the `chore(harness): …` commit), then mark the bad GitHub release as a
pre-release or delete its assets. Machines pinned with `ORRERY_VERSION` are unaffected. For the relay
image, re-tag `latest` to the previous version.

## 4 · Rotate secrets

### `RELAY_TOKEN`

Shared by the cloud (it guards `/api/v1/relay/*` and authorises `/hint`) and every relay. Nodes do
not hold it.

1. `openssl rand -base64 32` → the new token.
2. Set it on every relay (`.env` or `/etc/orrery/relay.env`) and on the cloud (`cloud/.env`).
3. Restart them together: `docker compose -f cloud/docker-compose.yml up -d cloud relay` (one image),
   `docker compose up -d relay` / `systemctl restart orrery-relay` (separate relays); on a host
   install, `systemctl restart orrery-cloud orrery-relay`.
4. Check: `orrery machines` lists machines online; attaching a session works; a config key changed in
   the web app reaches a machine (the cloud's `/hint` to the relay uses the new token).
5. Check the old token is dead: `curl -s -o /dev/null -w '%{http_code}' -X POST -H "Authorization:
   Bearer <old>" -H 'Content-Type: application/json' -d '{"machine_id":"x"}' https://<relay>/hint`
   → `401` (the same on `/revoke`, and on the cloud's `/api/v1/relay/verify`).

Restarting a relay drops every socket on it: nodes reconnect with backoff (back in about a second
in the drill) and attached clients re-attach. Between the two restarts, the side still on the old
token cannot verify new clients or report presence. Keep the gap under a minute. Drilled 2026-10-13
on host binaries (`scripts/stack/drill.py`, docs/stack-walkthrough.md).

### `CLOUD_MASTER_KEY`

1. Take a backup (§5) and keep the **old** key with it: a backup restores only with the key current
   when it was taken.
2. `docker compose -f cloud/docker-compose.yml stop cloud` (a clean stop drains, see §6 "Graceful stop").
3. `docker compose -f cloud/docker-compose.yml run --rm -e CLOUD_NEW_MASTER_KEY=<new> cloud rotate-key`
   → `re-wrapped <n> data keys. Restart the server with CLOUD_MASTER_KEY set to the new key.` Every
   account's data key is re-wrapped in one transaction; the sealed values are not rewritten. If any
   data key does not open under the old key, it exits 1 naming the account and **nothing** changes.
4. Set `CLOUD_MASTER_KEY=<new>` in `cloud/.env`, `up -d cloud`, `curl /readyz`.
5. Check: change any config key in the web app; the machines get their config on the next hint
   (`GET /api/v1/config/deliveries` gains a row listing the secret keys).

A server started with the wrong key — the old one after a rotation, or a typo — **refuses to start**:
`orrery-cloud: CLOUD_MASTER_KEY does not open <n> of the vault's <m> data keys (account <id> first).
After orrery-cloud rotate-key, start with the key that was CLOUD_NEW_MASTER_KEY; a restored backup
needs the key current when it was taken. Nothing was changed.` (exit 1, before it binds; no row is
written). A second `rotate-key` from the old key is refused the same way. Drilled 2026-10-13 on the host
stack (`walkthrough.py vault`, docs/stack-walkthrough.md).

### Tokens of a person or a machine

A lost device: revoke its token in the web app (`DELETE /api/v1/tokens/:id`) or remove the machine (revokes
every token it held). The relay honours a revocation within 60 s.

### Other secrets

`GITHUB_CLIENT_SECRET`, `SMTP_URL`, `STRIPE_*`, `HETZNER_TOKEN`, `VAPID_PRIVATE_KEY`: replace in
`cloud/.env` and restart `cloud`. A new VAPID key invalidates every push subscription (phones must
subscribe again).

## 5 · Backups and restore

Only the cloud holds state: one SQLite file (`/data/orrery-cloud.db` in the `cloud-data` volume).
Relays hold nothing. Machines hold their own sessions (`~/.orrery/`), which are theirs to back up.

- The compose `backup` service runs an online `.backup` at start and daily into `cloud/backups/`
  (`CLOUD_BACKUP_DIR`), 14 days kept. One now: `docker compose -f cloud/docker-compose.yml restart backup`.
- Copy `cloud/backups/` off the host (e.g. `restic`/`rclone` from cron). Keep `CLOUD_MASTER_KEY`
  in a different place (a password manager), never beside the backups.
- **Restore:** `cloud/README.md` "Backups" has the commands: stop `cloud` and `backup`, copy the
  backup over `/data/orrery-cloud.db` from inside the `backup` service (`docker compose run --rm
  --no-deps backup "cp … && rm -f …-wal …-shm && chown orrery:orrery /data/orrery-cloud.db"`),
  `up -d --wait`, `curl /readyz`. The `chown` is required (backups are root's, the server is
  uid 10001). Drilled 2026-10-13 on a wiped volume: account, machine, the terminal's token and
  vault secrets came back, the node never re-joined and got its decrypted config on the next hint.
  Repeat the drill every quarter in a scratch compose project (`-p <name>`, other ports).
- **After a restore**, the reconcile job never deletes a labelled server or firewall it has no
  instance row for: it logs `reconcile: a labelled resource has no instance row` (error) and keeps
  it. Those are instances ordered after the backup. Match each to its Stripe subscription and the
  account, then restore the row or destroy the server and cancel the subscription by hand.
- **A host install** (systemd units, no compose) has no `backup` service. The same online backup,
  safe while the server writes, from a timer or cron (paths are examples: the database is
  `CLOUD_DATABASE_URL`; no cloud unit file ships yet, only `cloud/deploy/relay/orrery-relay.service`):
  ```bash
  sqlite3 /var/lib/orrery-cloud/orrery-cloud.db ".backup '/var/backups/orrery-cloud/orrery-cloud-$(date -u +%Y%m%dT%H%M%SZ).db'"
  sqlite3 /var/backups/orrery-cloud/orrery-cloud-<UTC time>.db "pragma integrity_check"   # ok
  ```
  Restore: `systemctl stop orrery-cloud`, copy the backup over `CLOUD_DATABASE_URL`'s file, delete
  its `-wal` and `-shm`, `chown` it to the server's user, `systemctl start orrery-cloud`, `curl /readyz`.
  Drilled 2026-10-13 on host binaries after an upgrade (restored into a fresh directory): account,
  machine, the terminal's token and the vault secret were there, the node came back without a join.

## 6 · Upgrades

| What | How | Rollback |
|---|---|---|
| Cloud | `git pull && docker compose -f cloud/docker-compose.yml pull && … up -d` (migrations run at start; backup first) | restore the backup, pin the previous `ORRERY_CLOUD_TAG` |
| Relay | pin `ORRERY_RELAY_TAG`, `docker compose pull relay && docker compose up -d relay` | pin the previous tag |
| Cloud on a host | backup (§5), `systemctl stop orrery-cloud`, replace the binary, `systemctl start orrery-cloud` (migrations run at start) | restore the backup, the previous binary |
| A machine | `curl -fsSL https://getorrery.dev/install.sh \| sh`, then `orrery node down && orrery node up` (host sessions come back **hibernated**, see below) | `ORRERY_VERSION=<previous>` |
| An instance | same as a machine, over SSH (when the owner set keys); otherwise recreate | — |

A relay restart drops every socket; nodes reconnect with backoff and clients re-attach with `since`.
Order for a breaking wire change: relay and cloud first, nodes after (the wire is additive so far).
The installer moves a running binary aside instead of overwriting it, so a node keeps running until
it is restarted.

What a person sees, drilled 2026-10-13 on host binaries from `50b8694` (before migrations 0004–0007)
to HEAD (`scripts/stack/drill.py`, docs/stack-walkthrough.md):

- **Cloud and relay first.** Sessions survive it: the old node reconnects in about a second with
  the token it holds (no join; still one node token for the machine), its sessions stay listed and
  attachable from old and new CLIs, vault secrets decrypt and deliver, web sign-ins stay valid.
- **Then each machine.** `node down` closes the runs of the node's **host** sessions and writes
  them down (`~/.orrery/node/host-sessions.json`, also rewritten on every session start, run and
  end, so a crash or a reboot keeps them too); `node up` brings them back **hibernated** — the cloud
  shows them `hibernated`, not gone — and the first attach or message resumes each from its session
  store, earlier turns replayed (harness decision 0048; container sessions were already restored).
  It comes back online without a join. A node from before this change (the drill's `50b8694`)
  kept no such record: upgrading **from** it still ends its host sessions, once.
- **Upgrade the cloud before the nodes.** A node that says `hibernated` in its heartbeat needs the
  cloud's migration `0008_session_hibernated`; an older cloud refuses that heartbeat
  (`bad_session_state`) and shows the machine offline until it is upgraded.
- A node whose token was lost or revoked signs in again; the pre-nonce sign-in of an older node is
  accepted with a warning until the next release (readiness entry 122).

### Graceful stop (drain)

On SIGTERM (what `docker stop` and Kubernetes send) or Ctrl-C — on Windows also Ctrl-Break, console
close and system shutdown — `orrery-cloud`:

1. turns `/readyz` to `503 {"error":"draining"}` while it **still accepts** connections, for
   `CLOUD_DRAIN_GRACE_SECS` (default 2): the load balancer's readiness probe takes it out;
2. closes the listener: new connections are refused; requests in flight finish (a keep-alive
   connection gets `Connection: close`);
3. exits 0 when the last one is done (`orrery-cloud stopped: drained` in the log), or exits 1 once
   `CLOUD_DRAIN_TIMEOUT_SECS` (default 25) have passed after the listener closed, naming the timeout.

The orchestrator must send SIGTERM and wait at least grace + timeout + a margin before SIGKILL: the
compose file's `stop_grace_period: 30s` covers the defaults (2 + 25). Raise both together. Set the
grace to at least your load balancer's probe interval × failure threshold.

For a drill, or an orchestrator that cannot signal the process: `POST /admin/drain` with
`Authorization: Bearer $CLOUD_METRICS_TOKEN`, from loopback and not through a proxy
(`docker compose exec cloud curl -s -X POST -H "Authorization: Bearer $CLOUD_METRICS_TOKEN"
http://127.0.0.1:8787/admin/drain` → `202 {"draining":true,"grace_secs":2,"timeout_secs":25}`).
Without the token set, the route answers 403 saying so. Drilled 2026-10-13 on the host stack with a
6 s request in flight (`walkthrough.py vault`): `/readyz` 503 during the grace, a new connection refused
after it, the request answered 200, the process gone 6 s after the drain on the clean path.

## 7 · Monitoring

| Endpoint | Answers | Use |
|---|---|---|
| `GET https://<cloud>/healthz` | the process is up | liveness, Docker `HEALTHCHECK` (`orrery-cloud healthcheck`) |
| `GET https://<cloud>/readyz` | `{"ok":true,"database":"ok"}`; `503 draining` while stopping (§6) | readiness, external uptime check |
| `GET https://<relay>/health` | `{"ok":true}` | relay liveness |
| `GET https://<relay>/info` | `{cloud_url, version}` | which cloud and version a relay runs |
| `GET https://<cloud>/metrics` | Prometheus text: requests by route template and status, machines by presence, sessions by state, instances, pending node commands, pushes and relay hints sent/failed | scrape with `Authorization: Bearer $CLOUD_METRICS_TOKEN`; from the host itself, loopback needs no token (`docker compose exec cloud curl -s http://127.0.0.1:8787/metrics`) |
| web app → a session → **Activity** | turns, tokens, cost, how long, idle, the container's CPU and memory, last error; the log tail | what one session is doing (also `GET /api/v1/sessions/:machine/:session/{metrics,logs}`) |
| `orrery node status --json` | `running`, sessions | on a machine |
| `orrery machines --json` | presence of every machine | from any signed-in client |

Logs: `docker compose logs -f cloud|relay|caddy`; `CLOUD_LOG_FORMAT=json` for a log shipper; every
response carries a request id. Alert on: `/readyz` failing twice, certificate expiry under 14 days,
the disk under 15 % (SQLite + backups), a backup older than 26 h, many `node failed the challenge`
lines in the relay log. From `/metrics`: a rising `orrery_cloud_http_requests_total{status=~"5.."}`,
`orrery_cloud_relay_hints_total{result="failed"}` growing (the relay is unreachable from the control
plane: nodes start late), `orrery_cloud_push_total{result="failed"}` growing (VAPID or push service),
`orrery_cloud_node_commands_pending` that stays up (nodes not picking work up),
`orrery_cloud_machines{presence="offline"}` jumping (relay or network). Set `CLOUD_METRICS_TOKEN` in
`cloud/.env` before exposing a scraper; without it only loopback reads `/metrics`.

A session's log on the control plane is a tail (500 lines) the node sends when someone looks: node
events (started, turns, consent asked and answered, hibernated, resumed, stopped, errors), a
container's setup output and the stderr of its `orrery serve` (warnings and errors by default). The
transcript is never in it. On the machine itself the node's own log is `~/.orrery/node/node.log` (or the
systemd journal, `journalctl -u orrery-node`).

### Unpaid accounts and the audit log

How both work, with their limits: [`cloud/README.md`](../cloud/README.md#unpaid-machines). For the operator:

- `docker compose logs cloud | grep unpaid:` lists what could not be done: a mail that did not go, an account
  with no address, a step the provider refused. Nothing happens to a machine whose mail did not go.
- Before setting `CLOUD_PAST_DUE_DESTROY=1`, check in Stripe that the webhook delivers: a payment Cloud never
  hears of would end in a deletion.
- What Cloud did to an account, on the server:
  `docker compose exec backup sqlite3 /data/orrery-cloud.db "SELECT datetime(at, 'unixepoch'), action, detail FROM audit_log WHERE account_id = '<id>' ORDER BY id"`.

## 8 · Incidents

1. **Contain.** Leaked `RELAY_TOKEN`: rotate (§4). Leaked node or client token: revoke it / remove
   the machine. Leaked master key: rotate it now, then rotate every provider key in the vault (the
   old key opens old backups). Compromised instance: destroy it in the web app (billing stops, its
   tokens go with it); create a fresh one. A bad release: §3 "Pull a bad release".
2. **Preserve.** Before restarting anything: `docker compose logs > incident-<date>.log`, a copy of
   the database (`.backup`), and the Caddy access log.
3. **Assess.** The `audit_log` table has the sign-ins, runs and secret deliveries of each account (a year
   of them), `config_deliveries` which machines received which secret keys and when; the relay log says which machines connected; Caddy's log has addresses and routes (no
   tokens).
4. **Recover and record.** Restore from a backup if data was altered; write what happened and what
   changed into `docs/release-readiness.md`'s decisions log or a new decision.

Contacts and escalation are the operator's to fill in before the first public release.
