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

Install URLs: `https://orrery.kouji.dev/install.sh` and `/install.ps1` (the landing site);
`https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/harness-latest.json` (latest
manifest); `…/releases/download/harness-vX.Y.Z/harness-latest.json` (one version).

## 2 · Deploy

**Orrery Cloud (one image).** Follow `cloud/README.md` "On a server": a VPS with Docker, DNS for
`CLOUD_DOMAIN`, ports 80 + 443, `cloud/.env` from `.env.example` (`CLOUD_MASTER_KEY` and
`RELAY_TOKEN` from `openssl rand -base64 32` each), `docker compose -f cloud/docker-compose.yml up -d`,
then `curl https://<domain>/readyz` and `curl https://<domain>/relay/info`. The relay is under
`/relay`: machines join and terminals sign in with `https://<domain>/relay`. A test deployment
without a public name (`CLOUD_TLS=internal`, other ports, clients trusting Caddy's root through
`[cloud] tls_ca`) is in the README, "A test deployment"; it was run end to end on 2026-10-13. Set `CLOUD_INSTALL_URL=https://orrery.kouji.dev/install.sh`
(the default, `<base>/install.sh`, is the cloud's own origin, which serves the web app there).

**A relay of its own.** Follow `cloud/deploy/relay/README.md`: DNS for the relay, only 443 open,
`.env` with `CLOUD_URL` and the cloud's `RELAY_TOKEN`, `docker compose up -d`, then point the cloud
at it (`CLOUD_RELAY_URL=wss://<relay>`, `CLOUD_RELAY_HTTP_URL=https://<relay>`).

**A machine.** `curl -fsSL https://orrery.kouji.dev/install.sh | sh`, then
`orrery node join https://<relay>` (device code) and `orrery node up --install`. In one line:
`curl -fsSL https://orrery.kouji.dev/install.sh | ORRERY_RELAY=https://<relay> sh`.

**A cloud instance.** Cloud-init installs and joins. With the install script it needs one line
(the join file is shredded by the script after a successful join):

```yaml
runcmd:
  - curl -fsSL https://orrery.kouji.dev/install.sh | ORRERY_JOIN_ENV=/etc/orrery/join.env sh
```

## 3 · Releases

```bash
pnpm release:harness patch            # or: release (next minor); --dry-run prints the version
```

Stamps `orrery-cli` and `orrery-relay` to one version, commits, tags `harness-vX.Y.Z`, pushes. The
tag runs `harness-release.yml` (four targets, `SHA256SUMS`, `harness-latest.json`, release in
`orrery-releases`, never marked latest — that is the ADE's) and `relay.yml` (multi-arch image). The
ADE's `pnpm release` and its `v*` tags are separate and untouched. A build without publishing:
dispatch `Harness release` with the tag and `publish` off.

Secrets: `RELEASES_TOKEN` (write to `kouji-dev/orrery-releases`, same as the ADE release);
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
   `docker compose up -d relay` / `systemctl restart orrery-relay` (separate relays).
4. Check: `orrery machines` lists machines online; attaching a session works.

During the gap, a relay with the old token cannot verify new clients or report presence; nodes and
attached clients stay connected. Keep the gap under a minute.

### `CLOUD_MASTER_KEY`

`cloud/README.md` "Rotate the master key": stop `cloud`, run
`orrery-cloud rotate-key` with `CLOUD_NEW_MASTER_KEY`, set the new key in `cloud/.env`, start. Every
data key is re-wrapped in one transaction; nothing changes if any key does not open. **Keep the old
key** with the backups taken under it — a backup restores only with the key current when it was taken.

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

## 6 · Upgrades

| What | How | Rollback |
|---|---|---|
| Cloud | `git pull && docker compose -f cloud/docker-compose.yml pull && … up -d` (migrations run at start; backup first) | restore the backup, pin the previous `ORRERY_CLOUD_TAG` |
| Relay | pin `ORRERY_RELAY_TAG`, `docker compose pull relay && docker compose up -d relay` | pin the previous tag |
| A machine | `curl -fsSL https://orrery.kouji.dev/install.sh \| sh`, then `orrery node down && orrery node up` | `ORRERY_VERSION=<previous>` |
| An instance | same as a machine, over SSH (when the owner set keys); otherwise recreate | — |

A relay restart drops every socket; nodes reconnect with backoff and clients re-attach with `since`.
Order for a breaking wire change: relay and cloud first, nodes after (the wire is additive so far).
The installer moves a running binary aside instead of overwriting it, so a node keeps running until
it is restarted.

## 7 · Monitoring

| Endpoint | Answers | Use |
|---|---|---|
| `GET https://<cloud>/healthz` | the process is up | liveness, Docker `HEALTHCHECK` (`orrery-cloud healthcheck`) |
| `GET https://<cloud>/readyz` | `{"ok":true,"database":"ok"}` | readiness, external uptime check |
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

## 8 · Incidents

1. **Contain.** Leaked `RELAY_TOKEN`: rotate (§4). Leaked node or client token: revoke it / remove
   the machine. Leaked master key: rotate it now, then rotate every provider key in the vault (the
   old key opens old backups). Compromised instance: destroy it in the web app (billing stops, its
   tokens go with it); create a fresh one. A bad release: §3 "Pull a bad release".
2. **Preserve.** Before restarting anything: `docker compose logs > incident-<date>.log`, a copy of
   the database (`.backup`), and the Caddy access log.
3. **Assess.** The `config_deliveries` audit table says which machines received which secret keys
   and when; the relay log says which machines connected; Caddy's log has addresses and routes (no
   tokens).
4. **Recover and record.** Restore from a backup if data was altered; write what happened and what
   changed into `docs/release-readiness.md`'s decisions log or a new decision.

Contacts and escalation are the operator's to fill in before the first public release.
