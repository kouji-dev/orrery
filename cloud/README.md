# Orrery Cloud — deploy and run

Orrery Cloud is the control plane and the web app in one server (platform decision
[0002](../docs/decisions/0002-the-control-plane-is-the-web-app.md), plan [03](../docs/plans/03-cloud.md)),
plus the relay (plan [02](../docs/plans/02-relay.md)). This page is the operator's runbook.

| Path | What |
|---|---|
| `server/` | `orrery-cloud`, the Rust server (`/api/v1`, see [`server/README.md`](server/README.md) and [API additions](#api-additions) below) |
| `web/` | the Angular + kouji-ui web app, served by the server from `CLOUD_WEB_DIST` |
| `image/` | the universal session image instances pull (decision 0006); not this deployment |
| `Dockerfile` | one image: `orrery-cloud`, `orrery-relay`, the built web app |
| `docker-compose.yml` | the server, the relay, Caddy (TLS) and a daily backup |
| `Caddyfile` | routes and TLS |
| `.env.example` | every setting, to copy to `.env` |

## Run it

### Locally, for development

```bash
CLOUD_DEV=1 cargo run -p orrery-cloud            # http://127.0.0.1:8787; mails and pushes go to the log
pnpm -C cloud/web dev                            # http://localhost:4310, /api and /relay/attach proxied to :8787 / :8790
cargo test -p orrery-cloud --test production csrf  # one area; every outside service is mocked
```

The whole platform at once (server, relay, a node joined by device code, the CLI signed in) is
`python scripts/stack/stack.py up` (`up.ps1` / `up.sh`); the web app on top of it is
`pnpm -C cloud/web dev:stack`. Walkthrough and results: [`docs/stack-walkthrough.md`](../docs/stack-walkthrough.md).

`CLOUD_DEV=1` allows a missing master key (a fixed dev key), the log mailer and the mock billing.
Never set it on a server people use.

### On a server (first run)

You need a Linux VPS with Docker (Compose v2), a DNS `A`/`AAAA` record for your domain pointing at
it, and ports 80 and 443 open. Instances need a Hetzner Cloud project; billing needs Stripe.

1. **Get the files.** `git clone https://github.com/kouji-dev/orrery && cd orrery`
2. **Settings.** `cp cloud/.env.example cloud/.env`, then fill in:
   - `CLOUD_DOMAIN`, and `CLOUD_MASTER_KEY` and `RELAY_TOKEN` from `openssl rand -base64 32` each.
     **Store the master key outside the server** (a password manager): every secret in the
     database and every backup is unreadable without it.
   - GitHub sign-in: create an OAuth app with the callback
     `https://<CLOUD_DOMAIN>/api/v1/auth/github/callback`; set `GITHUB_CLIENT_ID`/`_SECRET`.
   - Email sign-in: `SMTP_URL` and `SMTP_FROM`. Without them, magic links are off (the sign-in page
     says so) and GitHub is the only way in.
   - Push: `docker compose -f cloud/docker-compose.yml run --rm cloud vapid-keys`, paste
     `VAPID_PRIVATE_KEY`, set `VAPID_SUBJECT` to a contact (`mailto:`).
   - Instances: `HETZNER_TOKEN` (read/write API token of the project).
   - Billing: `STRIPE_SECRET_KEY`; one monthly EUR price per size in `STRIPE_PRICES`
     keyed by size name (`cx23=price_…,cx33=price_…,cx43=price_…`, the names in `CLOUD_SIZES` /
     [`sizes.toml`](sizes.toml); an old name like `cx22` is not looked up: its price was the old one) or a product in `STRIPE_PRODUCT` (inline prices
     from the size table). Add a webhook endpoint `https://<CLOUD_DOMAIN>/api/v1/billing/stripe/webhook`
     with the events `payment_method.attached`, `customer.subscription.deleted`,
     `invoice.payment_failed` and `invoice.paid`; set `STRIPE_WEBHOOK_SECRET` to its signing secret.
     The server refuses to start with `HETZNER_TOKEN` and no Stripe (instances would run unbilled).
3. **Start.** `docker compose -f cloud/docker-compose.yml up -d`. Caddy gets the certificate on the
   first request.
4. **Check.** `curl https://<CLOUD_DOMAIN>/readyz` → `{"ok":true,"database":"ok"}` and
   `curl https://<CLOUD_DOMAIN>/relay/info` → `{"cloud_url":"https://<CLOUD_DOMAIN>",…}`;
   `docker compose -f cloud/docker-compose.yml ps` shows `cloud` and `relay` healthy and one
   `backup: /backups/orrery-cloud-….db` line in `docker compose … logs backup` (it backs up at start).
   Open the domain, sign in, then on a machine `orrery node join https://<CLOUD_DOMAIN>/relay` and,
   on a terminal, `orrery login https://<CLOUD_DOMAIN>/relay`. The relay lives under `/relay`:
   `https://<CLOUD_DOMAIN>` alone is the web app and cannot answer `/info`.

### A test deployment (no public name)

The same compose file, run end to end on one machine on 2026-10-13 (docs/release-readiness.md
§3): Caddy's own CA instead of Let's Encrypt, other ports, a mail catcher for sign-in. `cloud/.env`:

```bash
CLOUD_DOMAIN=orrery.localtest.me          # resolves to 127.0.0.1 / ::1
CLOUD_TLS=internal                        # Caddy's local CA
CLOUD_HTTP_PORT=8080
CLOUD_HTTPS_PORT=8443
CLOUD_BASE_URL=https://orrery.localtest.me:8443        # the port is part of every public URL
CLOUD_RELAY_URL=wss://orrery.localtest.me:8443/relay
SMTP_URL=smtp://mailpit:1025                           # a mailpit service added by an override file
# + CLOUD_MASTER_KEY, RELAY_TOKEN as above
```

```bash
docker compose -f cloud/docker-compose.yml up -d --build --wait
docker compose -f cloud/docker-compose.yml cp caddy:/data/caddy/pki/authorities/local/root.crt ./caddy-root.crt
```

Clients trust that root with the configuration key `[cloud] tls_ca = "<path>/caddy-root.crt"` in
`~/.orrery/config.toml` (or `ORRERY_TLS_CA` for one process); `curl --cacert caddy-root.crt`
(on Windows also `--ssl-no-revoke`). Then `orrery node join https://orrery.localtest.me:8443/relay`,
`orrery login https://orrery.localtest.me:8443/relay`, `orrery machines`, `orrery attach
<machine>/<session>` all go through Caddy over https/wss. The root changes when the `caddy-data`
volume is removed. Port 80's redirect drops a non-default port: use the https URL directly.

### Environment

| Variable | Default | What |
|---|---|---|
| `CLOUD_DOMAIN` | — (compose) | Public host name; Caddy's certificate; compose derives `CLOUD_BASE_URL` and `CLOUD_RELAY_URL` from it |
| `CLOUD_TLS` | `acme` (compose) | Caddy's certificate: `acme` (Let's Encrypt) or `internal` (Caddy's own CA, a test deployment) |
| `CLOUD_HTTP_PORT`, `CLOUD_HTTPS_PORT` | `80`, `443` (compose) | Host ports Caddy is published on; anything but 443 also needs `CLOUD_BASE_URL` and `CLOUD_RELAY_URL` with the port |
| `CLOUD_BACKUP_DIR`, `CLOUD_BACKUP_EVERY` | `./backups` (= `cloud/backups`), `86400` (compose) | Where the `backup` service writes, and the seconds between backups (one is taken at start) |
| `RELAY_PUBLIC_CLOUD_URL` | compose: `CLOUD_BASE_URL` | The relay's: the cloud URL `/relay/info` tells clients (it reaches the cloud itself at `http://cloud:8787`) |
| `CLOUD_BASE_URL` | `http://localhost:8787` | Public URL: links, redirects; `https` turns on `Secure` cookies and HSTS |
| `CLOUD_BIND` | `127.0.0.1:8787` (image: `0.0.0.0:8787`) | Listen address |
| `CLOUD_DATABASE_URL` | `sqlite://orrery-cloud.db` (image: `/data/orrery-cloud.db`) | SQLite file |
| `CLOUD_MASTER_KEY` | required | base64 of 32 bytes; wraps every account's data key |
| `CLOUD_NEW_MASTER_KEY` | — | Only for `orrery-cloud rotate-key` |
| `CLOUD_DEV` | off | `1`: dev key, log mailer, mock billing allowed |
| `CLOUD_WEB_DIST` | unset (image: `/app/web`) | Built web app; any non-API path falls back to `index.html` |
| `CLOUD_CORS_ORIGINS` | none | Other origins allowed to call the API with cookies, comma-separated |
| `CLOUD_RATE_LIMIT` | `20` | Attempts per minute per address on sign-in, pairing codes, node auth and joins |
| `CLOUD_TRUST_PROXY` | off (image: on) | Client address = last `X-Forwarded-For` hop (only behind one proxy, like Caddy here) |
| `CLOUD_LOG_FORMAT` | text | `json` for one JSON object per line |
| `CLOUD_METRICS_TOKEN` | unset | Bearer for `GET /metrics` (unset → loopback that no proxy forwarded) and for `POST /admin/drain` (which also needs that loopback; unset → off) |
| `CLOUD_DRAIN_GRACE_SECS` | `2` | After SIGTERM / Ctrl-C: `/readyz` 503 while connections are still taken (`docs/operations.md` §6) |
| `CLOUD_DRAIN_TIMEOUT_SECS` | `25` | Then how long in-flight requests may take; past it the process exits 1 |
| `RUST_LOG` | `orrery_cloud=info,info` | Log filter |
| `GITHUB_CLIENT_ID`, `GITHUB_CLIENT_SECRET` | unset | GitHub sign-in |
| `GITHUB_OAUTH_BASE`, `GITHUB_API_BASE` | `https://github.com`, `https://api.github.com` | Where sign-in authorizes and exchanges the code, and the REST API it reads `/user`, `/user/emails` from; leave unset unless on GitHub Enterprise (`https://<host>`, `https://<host>/api/v3`) or a test stand-in |
| `SMTP_URL`, `SMTP_FROM` | unset | Magic-link mail (`smtps://user:pass@host`, `smtp://user:pass@host?tls=required`) |
| `VAPID_PRIVATE_KEY`, `VAPID_SUBJECT` | unset | Web Push; `orrery-cloud vapid-keys` makes a key |
| `CLOUD_PUSH_ENDPOINT_ALLOW` | unset | Extra push service hosts for a self-hosted Web Push service, comma-separated (`push.example.com`, `*.push.example.com`). FCM, Mozilla, Apple and WNS are always allowed; anything else is refused at subscribe and send. A bad entry stops the start |
| `HETZNER_TOKEN` | unset | Cloud instances |
| `HETZNER_FIREWALL_ID` | unset | An extra firewall of yours on every instance (each instance also gets its own) |
| `CLOUD_SIZES` | unset → built-in table | Path to a size catalogue in the format of [`sizes.toml`](sizes.toml) (name, label, Hetzner `server_type`, specs, `provider_cents`, `fee_cents`, `max_sessions`, `reserve_memory`): a provider rename or new price is a file edit and a restart. In compose the path is inside the container: put the file in the data volume (`/data/sizes.toml`) |
| `STRIPE_SECRET_KEY`, `STRIPE_WEBHOOK_SECRET` | unset | Billing; unset → recording mock (dev only with instances) |
| `STRIPE_PRICES`, `STRIPE_PRODUCT` | unset | Price per size, or a product for inline prices |
| `STRIPE_API_BASE` | `https://api.stripe.com` | Tests only |
| `RELAY_TOKEN` | unset | Shared with the relay: its `/relay/*` hooks here, our `/hint` there |
| `CLOUD_RELAY_URL` | base URL (compose: `wss://<domain>/relay`, overridable in `cloud/.env`) | Where nodes and instances reach the relay |
| `CLOUD_RELAY_HTTP_URL` | from `CLOUD_RELAY_URL` (compose: `http://relay:8790`) | Where this server calls the relay's `/hint` |
| `CLOUD_TLS_CA` | unset | A PEM CA file this server trusts when it calls the relay, on top of the platform's roots: a relay serving a dev or private CA's certificate (`orrery-relay gen-dev-cert` writes `ca.pem`; `stack.py --tls` sets it). The CLI's counterpart is `[cloud] tls_ca`. A file that does not read or holds no certificate stops the server with the fix |
| `CLOUD_IMAGE`, `CLOUD_INSTALL_URL` | see `server/README.md` | What cloud-init installs on an instance |

### Routes through Caddy

| Path | Goes to |
|---|---|
| `/relay/attach/<machine>/<session>` | relay `/client/<machine>/<session>` (WebSocket; the web app's chat) |
| `/relay/*` | relay (`/relay/node` for nodes, `/relay/info`) |
| `/relay/hint` | refused (internal: the control plane calls the relay directly) |
| everything else | `orrery-cloud`: `/api/v1/*`, `/healthz`, `/readyz`, `/metrics` (bearer only: a forwarded request is never loopback), the web app |

Caddy's access log drops the query string's `token`, cookies and `Authorization`.

## Backups

The `backup` service runs SQLite's online `.backup` at start and then once a day into
`cloud/backups/` (`CLOUD_BACKUP_DIR`; 14 days kept). It is safe while the server writes. The files
are written by root, mode 644. To take one now, restart the service (it backs up first):

```bash
docker compose -f cloud/docker-compose.yml restart backup
docker compose -f cloud/docker-compose.yml logs --tail 1 backup   # backup: /backups/orrery-cloud-<UTC time>.db
docker compose -f cloud/docker-compose.yml exec -T backup   sqlite3 /backups/orrery-cloud-<UTC time>.db "pragma integrity_check"   # ok
```

Copy backups off the machine. A backup holds secrets encrypted under `CLOUD_MASTER_KEY`; restore
needs the key that was current when it was taken.

**Closed accounts stay in backups until they rotate out.** `DELETE /api/v1/account` removes the
account's rows from the live database at once, but every backup taken before keeps them (the
vault key still sealed) until it is deleted after 14 days, as the privacy notice says (§4, §5).
Copies taken off the machine must be deleted on the same schedule. A restore brings closed
accounts back: after one, close again any account closed since that backup was taken (the `audit`
log line `account closed` names each account id).

**Restore** (drilled 2026-10-13: volume wiped, restored, account, machine, client token and vault
secrets back; the node never re-joined). `backup` has root, the data volume and the backups, so the
copy runs in it:

```bash
C="docker compose -f cloud/docker-compose.yml"
$C stop cloud backup
# only when the volume itself is lost or replaced:  $C rm -f cloud backup && docker volume rm orrery-cloud_cloud-data
$C run --rm --no-deps backup "cp /backups/orrery-cloud-<UTC time>.db /data/orrery-cloud.db   && rm -f /data/orrery-cloud.db-wal /data/orrery-cloud.db-shm   && chown orrery:orrery /data/orrery-cloud.db"
$C up -d --wait
curl https://<CLOUD_DOMAIN>/readyz
```

The `chown` matters: the server runs as `orrery` (uid 10001) and the backup is root's. From Git Bash
on Windows, `export MSYS_NO_PATHCONV=1` first, or `/data/…` becomes a Windows path. Nodes stay
connected to the relay through the restore and their heartbeats resume; `orrery machines` and
attaching work at once.

## Upgrade

```bash
git pull
docker compose -f cloud/docker-compose.yml pull     # or: up -d --build to build here
docker compose -f cloud/docker-compose.yml up -d
```

Migrations (`server/migrations/*.sql`) run at start, in order, each once, in a transaction.
They only add; there is no down migration, so take a backup before upgrading and restore it to roll
back. `docker stop` sends SIGTERM: the server stops accepting and finishes requests in flight
(30 s grace in compose).

## Rotate the master key

```bash
docker compose -f cloud/docker-compose.yml stop cloud
docker compose -f cloud/docker-compose.yml run --rm -e CLOUD_NEW_MASTER_KEY=<new> cloud rotate-key
# then set CLOUD_MASTER_KEY=<new> in cloud/.env
docker compose -f cloud/docker-compose.yml up -d cloud
```

Every account's data key is re-wrapped in one transaction; values sealed with the data keys are
untouched. If any key does not open under the old master key, nothing changes.
Started with the old key afterwards, the server refuses to start and names the key to use (exit 1,
nothing written). Full runbook and the 2026-10-13 drill: `docs/operations.md` §4.

## Security notes

- **Cookies.** `orrery_session`: HttpOnly, SameSite=Lax, `Secure` on https. `orrery_csrf`: readable
  by the page, SameSite=Strict, an HMAC of the session under a key derived from the master key.
- **CSRF.** A cookie-authenticated `POST`/`PUT`/`PATCH`/`DELETE` under `/api` must send
  `X-CSRF-Token` equal to the `orrery_csrf` cookie (or `GET /api/v1/csrf`); otherwise `403 csrf`.
  Bearer clients (TUI, ADE, nodes, the relay) are not cookie-borne and need nothing.
- **CORS.** Same-origin by default; `CLOUD_CORS_ORIGINS` adds origins (with credentials).
- **Rate limits.** In memory, per process, per address and route group; `429 rate_limited` with
  `Retry-After`. One server process is the supported deployment.
- **Logs.** One line per request with the route *template* (never a raw path or query), status,
  time and `x-request-id` (echoed in the response). No header, cookie, body, token or push endpoint is
  logged; SMTP is logged by host only.
- **Headers.** `nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: same-origin`, HSTS on https,
  `Cache-Control: no-store` on the API. No CSP yet (the Angular build needs a nonce setup first).
- **Instances.** Each gets its own Hetzner firewall: no inbound at all, or port 22 only when the
  owner gave SSH keys (keys only, no passwords). See decision 0008.

## Postgres

SQLite (WAL) is the default store. Postgres is built in: set `CLOUD_DATABASE_URL=postgres://user:pw@host/db`
(add `?schema=name` for a schema per environment) and the server runs on it, with its own migrations in
`server/migrations/postgres/`. `orrery-cloud migrate-to-postgres` copies an existing SQLite database over once.
Run more than one replica only on Postgres. Rate limits are kept in each process's memory, so with N
replicas a caller gets N times each limit.

The suites run against Postgres when `CLOUD_TEST_DATABASE_URL` names one; `tests/postgres.rs` holds what only
holds across replicas.

## Billing upkeep

The reconcile job (every five minutes) also keeps billing honest:

- a billing line whose cancel Stripe did not confirm stays open, and is cancelled again on each run until it is;
- an instance still `installing` 30 minutes after it was created fails, which deletes its server and ends its billing.

Limits:

- Closing an account while Stripe or the provider is failing stops short: what could go has gone, the rest is named in a `502 close_incomplete`, and the account stays (still `closing`, so it can create nothing) until a retry removes the rest.
- A lost reply to a subscription create is not found again by the loop; the create's idempotency key keeps a retry from making a second one.

## Monitoring

`GET /metrics` (root, not `/api/v1`) is Prometheus text: `orrery_cloud_http_requests_total{method,route,status}`
(the route *template*, never a raw path), `orrery_cloud_machines{presence}`, `orrery_cloud_sessions{state}`,
`orrery_cloud_instances{state}`, `orrery_cloud_node_commands_pending`, `orrery_cloud_push_total{result}`,
`orrery_cloud_relay_hints_total{result}`, `orrery_cloud_uptime_seconds`, `orrery_cloud_build_info{version}`.
Counters are per process and start at zero on a restart.

It answers a bearer equal to `CLOUD_METRICS_TOKEN`, or a request straight from loopback with no
`X-Forwarded-For`/`Forwarded` header (a request Caddy forwarded is refused without the token). Anything
else: `401` naming both ways.

```bash
curl -s -H "Authorization: Bearer $CLOUD_METRICS_TOKEN" https://<domain>/metrics | head
docker compose exec cloud curl -s http://127.0.0.1:8787/metrics       # loopback, no token
```

Per-session metrics and logs are for the person, in the web app (session view → Activity) and under
`/api/v1/sessions/:machine/:session/{metrics,logs}`; runbook in [`docs/operations.md`](../docs/operations.md) §7.

## API additions

New in this round; the full table is in [`server/README.md`](server/README.md) (to be merged there).
All under `/api/v1`; every error is `{error, message}`.

| Method | Path | Auth | What |
|---|---|---|---|
| GET | `/healthz`, `/readyz` (root, not `/api/v1`) | — | process up; database answers |
| GET | `/csrf` | person | `{header, token}` for cookie sessions |
| PATCH | `/me` `{display_currency?, name?}` | person | `/me` also returns `relay {url, attach_base}`, `push.vapid_public_key`, `billing {provider, card_required}`, `currencies` |
| POST | `/sessions` `{machine_id, repo, agent, prompt, branch?, model?}` | person | 202 `{id, machine_id, state: "starting", attach_url: "/relay/attach/<m>/<s>", woken}`; 409 `machine_offline` |
| POST | `/sessions/:machine/:session/stop` | person | 202 `stopping` (node told) or `cancelled` (start not picked up yet) |
| POST | `/machines/:id/restart` `{hard?}` | person | node restarts itself; `hard` reboots an instance's server |
| GET | `/node/commands` | node | pending `start_session` (with `prompt`), `stop_session`, `restart`, `logs {since}`; expire after 10 min |
| POST | `/node/commands/:id/ack` `{ok, error?, logs?: {lines: [{seq, at, level, source, text}]}}` | node | done/failed; the sealed prompt is erased; a `logs` ack's lines are stored (last 500 per session) |
| GET | `/sessions/:machine/:session/metrics` | person | `{state, turns, tokens, cost_usd, started_at, duration_s, last_activity_at, idle_s, cpu_pct, mem_bytes, mem_limit_bytes, last_error, reported_at}` |
| GET | `/sessions/:machine/:session/logs?since=<seq>` | person | `{lines, next, refreshing, note}`: the stored tail after `since`; queues a `logs` command for the node (at most every 2 s, none while one is pending, none for 60 s after the node refused one) |
| GET | `/metrics` (root) | `CLOUD_METRICS_TOKEN` or loopback | Prometheus text ([Monitoring](#monitoring)) |
| POST | `/admin/drain` (root) | `CLOUD_METRICS_TOKEN` **and** loopback | start the graceful stop, as SIGTERM does (`docs/operations.md` §6) |
| POST | `/node/heartbeat` (extended) | node | adds `uptime_s`, `latency_ms`, `location`, `extensions: [{id, version, enabled?, kind?}]`, and per session `branch`, `model`, `tokens {input, output}`, `cost_usd`, `open_in []`, `metrics {turns, started_at, last_activity_at, cpu_pct, mem_bytes, mem_limit_bytes, last_error}` (unknown keys dropped; absent keeps the last); answers `pending_commands` |
| POST | `/node/register` (extended) | node | adds `location`, `extensions` |
| GET | `/machines`, `/machines/:id` (extended) | person | adds `extensions`, `uptime_s` (live), `latency_ms`, `location` (or the instance's region), `restart_requested_at` |
| GET | `/sessions` (extended) | person | adds `attach_url`, `branch`, `model`, `tokens`, `cost_usd`, `open_in`, `metrics` (as `…/metrics` answers) |
| PUT | `/config`, `/machines/:id/config` | person | also `{keys: [{key, value, secret?}], delete?: [key]}`: all or nothing |
| — | `notify.*` keys | — | `notify.needs/done/failed/digest/quiet` (bool), `notify.quietStart/quietEnd` (`"HH:MM"`), `notify.utcOffset` (minutes); user layer only, never sent to nodes; pushes honour them (`needs` still comes through quiet hours) |
| GET / POST | `/ssh-keys` `{public_key, name?}` | person | owner SSH keys (fingerprint `SHA256:…`) |
| DELETE | `/ssh-keys/:id` | person | also removed from every instance |
| PUT | `/instances/:id/ssh-keys` `{key_ids}` | person | opens or shuts port 22 to match; node told (`/node/ssh-keys`) |
| GET | `/node/ssh-keys` | node | `{authorized_keys: [...]}` for its instance |
| POST | `/instances` (extended) | person | `ssh_keys: [id]`; 402 `card_required` when Stripe is on and no card is on file, 402 `past_due` while the last invoice is unpaid; responses carry `price.display` and `ssh_keys` |
| GET | `/instances/sizes[?currency=]` (extended) | — / person | each size has `display {currency, cents, rate, approximate}`; `display_currencies`, `card_required` |
| GET | `/billing` (extended) | person | `card {brand, last4, exp_month, exp_year}`, `card_required`, `status` (`ok`/`past_due`), `display`, per item `display` |
| POST | `/billing/card` | person | `{url}` of Stripe's hosted page to add a card; back to `/settings?card=added` |
| POST | `/billing/stripe/webhook` | Stripe signature | card attached, subscription deleted, invoice paid/failed; each event once, marked done only after it is handled (a failure answers 5xx and Stripe sends it again) |
| GET | `/push/vapid` | — | `{public_key}` for `PushManager.subscribe` |

`orrery-cloud` subcommands: `serve` (default), `rotate-key`, `vapid-keys`, `healthcheck`, `--version`.
