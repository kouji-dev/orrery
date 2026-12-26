# orrery-cloud — the control plane server

The server half of Orrery Cloud ([platform plan 03](../../docs/plans/03-cloud.md), provisioner and
billing from [plan 07](../../docs/plans/07-cloud-instance.md)). REST + JSON under `/api/v1`.

```bash
CLOUD_DEV=1 cargo run -p orrery-cloud            # http://127.0.0.1:8787, fixed dev key, mails to the log
cargo test -p orrery-cloud --test api pairing    # one area; never the whole workspace
```

## Environment

| Variable | Default | What |
|---|---|---|
| `CLOUD_DATABASE_URL` | `sqlite://orrery-cloud.db` | The store: a SQLite file (`sqlite://path`, a path, or `:memory:`), or Postgres (`postgres://user:pw@host:5432/db`, optional `?schema=name`) for more than one replica ("Storage") |
| `CLOUD_DB_POOL` | `10` | Postgres only: connections (calls at once) per replica |
| `CLOUD_BASE_URL` | `http://localhost:8787` | Public URL: links, redirects, `Secure` cookies when `https` |
| `CLOUD_BIND` | `127.0.0.1:8787` | Listen address |
| `CLOUD_MASTER_KEY` | required | base64 of 32 random bytes (`openssl rand -base64 32`); wraps every account's data key |
| `CLOUD_DEV` | off | `1`: allow a missing master key (fixed dev key, loud warning) |
| `GITHUB_CLIENT_ID`, `GITHUB_CLIENT_SECRET` | unset | GitHub sign-in; unset → `503 github_not_configured` |
| `GITHUB_OAUTH_BASE`, `GITHUB_API_BASE` | `https://github.com`, `https://api.github.com` | GitHub's OAuth (`/login/oauth/authorize`, `/login/oauth/access_token`) and REST (`/user`, `/user/emails`) bases; GitHub Enterprise, or the stand-in of `cloud/web/e2e/fake-github.ts` |
| `HETZNER_TOKEN` | unset | Cloud instances; unset → `503 instances_not_configured` |
| `HETZNER_FIREWALL_ID` | unset | Firewall attached to every instance (no inbound rules) |
| `HETZNER_API_BASE` | `https://api.hetzner.cloud/v1` | Hetzner's API root (a stand-in for rehearsals) |
| `CLOUD_PROVIDER` | `hetzner` | `fake-hetzner` (needs `CLOUD_DEV=1`): instances on the in-process fake Hetzner (`src/fake_hetzner.rs`, its `FAKE_HETZNER_*` variables in the module docs), which can boot each server's user data under real cloud-init (`FAKE_HETZNER_BOOT=docker:<image>` or `wsl:<distro>`). Rehearsals only: `stack.py up --fake-cloud` |
| `CLOUD_SIZES` | unset → built-in table | A TOML size catalogue (`[[size]]` rows: `name`, `label`, `server_type`, `vcpu`, `ram`, `disk`, `provider_cents`, `fee_cents`, `max_sessions`, `reserve_memory`; optional `session_memory`, `fits`, `aliases`). [`../sizes.toml`](../sizes.toml) is the built-in table in that format, documented field by field. Loaded at start; a bad file stops the server naming the size and the field. The provisioner creates the VPS as the size's `server_type`; `aliases` keep older names (`cx22`) working for existing instances and scripts |
| `RELAY_TOKEN` | unset | Bearer for `/relay/*`; unset → `503 relay_hook_disabled` |
| `CLOUD_RELAY_URL` | base URL | Written into the instance's join file |
| `CLOUD_IMAGE` | `ghcr.io/kouji-dev/orrery-universal:latest` | Universal image pre-pulled by cloud-init |
| `CLOUD_INSTALL_URL` | `https://getorrery.dev/install.sh` | Script cloud-init pipes to `sh` with `ORRERY_JOIN_ENV`: installs `orrery`, joins, starts the node |
| `CLOUD_RELAY_ATTACH_URL` | `<CLOUD_RELAY_URL>/client`, else `<base, ws>/relay/attach` | Absolute WebSocket base clients attach to (`attach_ws_url`, `/me` `relay.attach_base_url`) |
| `SMTP_URL` | unset | Recognised, not wired yet: mail goes to the log |
| `CLOUD_METRICS_TOKEN` | unset | Bearer for `GET /metrics` (unset → loopback that no proxy forwarded) and for `POST /admin/drain` (which also needs that loopback; unset → off) |
| `CLOUD_DRAIN_GRACE_SECS` | `2` | After SIGTERM / Ctrl-C: `/readyz` 503 while connections are still taken (`docs/operations.md` §6) |
| `CLOUD_DRAIN_TIMEOUT_SECS` | `25` | Then how long in-flight requests may take; past it the process exits 1 |
| `CLOUD_PAST_DUE_OFF_DAYS`, `CLOUD_PAST_DUE_DESTROY_DAYS`, `CLOUD_PAST_DUE_DESTROY` | `7`, `30`, off | What happens to a machine nobody pays ([`../README.md`](../README.md#unpaid-machines)) |
| `CLOUD_AUDIT_DAYS` | `365` | Days an audit row is kept; `0` keeps it |
| `CLOUD_TLS_CA` | unset | PEM CA trusted for calls to the relay (`/hint`, `/revoke`), on top of the platform's roots (`../README.md`) |

### Limits

Breaking one is a JSON error naming the variable: `413 too_large`, or `429 rate_limited` with
`Retry-After` (seconds). A value that is not a number stops the server at start. Buckets refill
evenly and hold a minute's worth; `0` turns a rate off. In memory, per process
(`cloud/server/src/web.rs`, `WebLimits`); refusals are counted in `/metrics` as
`orrery_cloud_limited_total{reason,limit}`. With several replicas each counts alone, so an address
gets up to `replicas ×` a limit: set the limits per replica (or rate-limit at the ingress). That is
accepted on purpose: they are abuse brakes, not quotas, and a shared bucket would put a database
write on every request. `/metrics` is per replica too; sum it across pods.

| Variable | Default | What |
|---|---|---|
| `CLOUD_MAX_BODY` | `1048576` (1 MiB) | Largest request body on any `/api` route |
| `CLOUD_MAX_CONFIG_BODY` | `4194304` (4 MiB) | On `PUT /config` and `PUT /machines/:id/config` |
| `CLOUD_MAX_LOGS_BODY` | `8388608` (8 MiB) | On `POST /node/commands/:id/ack` (a `logs` answer: 500 lines of up to 2000 characters) |
| `CLOUD_MAX_SESSION_BODY` | `33554432` (32 MiB) | On every `/node/sessions/…` push (entries, blobs). A turn holds its attachments inline (up to 10 MiB decoded, about 13.4 MiB as base64); a row over this blocks the rows after it, and the node warns once |
| `CLOUD_MAX_BUNDLE_BODY` | `268435456` (256 MiB) | On `PUT /node/handoffs/:id/bundle` (a moved session's workspace, decision 0014) and `PUT /node/sessions/:id/snapshot` (a hibernated one's, plan 13) |
| `CLOUD_RATE_LIMIT` | `20`/min per address | Sign-in (magic link start + verify, GitHub), pairing codes (start, approve, deny, show), `/node/auth`, `/instances/join` |
| `CLOUD_POLL_RATE_LIMIT` | `60`/min per address | `POST /pair/poll` (polled every 5 s) and `POST /relay/ticket` |
| `CLOUD_WRITE_RATE_LIMIT_IP` | `600`/min per address | Every `POST`/`PUT`/`PATCH`/`DELETE` under `/api` |
| `CLOUD_WRITE_RATE_LIMIT_TOKEN` | `300`/min per token | The same writes, per bearer or session cookie (keyed by a digest). Calls with `RELAY_TOKEN` skip both write buckets |
| `CLOUD_MAGIC_LINK_PER_EMAIL` | `5` per 15 min per address | Magic-link mails per normalised email (lowercased, `+tag` dropped), on top of `CLOUD_RATE_LIMIT`. An extra request still gets the usual `202` but no mail (no address enumeration); counted as `orrery_cloud_limited_total{reason="dropped",limit="magic-link-email"}`. `0` off |
| `CLOUD_TRUST_FORWARDED` (or `CLOUD_TRUST_PROXY`) | off (image: `CLOUD_TRUST_PROXY=1`) | The address is the last `X-Forwarded-For` hop; set only behind one proxy that writes it (Caddy), as `RELAY_TRUST_FORWARDED` on the relay |

## Auth

| Credential | How you get it | Sent as | Reaches |
|---|---|---|---|
| **web** session | GitHub or magic link | `orrery_session` cookie (HttpOnly, SameSite=Lax, 30 days) or bearer | everything a person does; the only one that approves pairings |
| **client** token | pairing, `kind: "client"` | `Authorization: Bearer occ_…`; expires 30 days after its last use (sliding) | person endpoints (masked config only); may not revoke a web session |
| **node** token | pairing, `kind: "node"`, instance join, or a signed `/node/auth` | `Authorization: Bearer ocn_…`; no expiry, revoked with its machine; one live per machine | `/node/*` only, bound to one machine; the only route to decrypted secrets |
| relay | `RELAY_TOKEN` | bearer | `/relay/*` |

Tokens are 256-bit random; only their SHA-256 is stored. An expired one is
`401 token_expired` (sign in again: `orrery login`, Settings → Orrery Cloud in the desktop app,
the sign-in page); an unknown or revoked one `401 unauthorized`. Every error is
`{ "error": "<code>", "message": "<what to do>" }`.

## Routes (`/api/v1`)

| Method | Path | Auth | What |
|---|---|---|---|
| GET | `/health` | — | `{ok:true}` |
| GET | `/auth/github/start` | — | 303 to GitHub; a random state, stored 10 min and set in the `orrery_oauth_state` cookie (HttpOnly, SameSite=Lax, `Path=/api/v1/auth/github`) that binds it to this browser |
| GET | `/auth/github/callback?code&state` | `orrery_oauth_state` cookie | state = cookie, single use, unexpired → server-side code exchange → sign in, or link by GitHub id, else by a **verified primary** email → session cookie, 303 to `CLOUD_BASE_URL/` (nothing in the request picks where it lands). Refused → 303 to `CLOUD_BASE_URL/sign-in?error=<code>` (`bad_state`, `github_denied`, `github_failed`, `bad_callback`, `github_not_configured`), the reason in the server log, the page says what to do |
| POST | `/auth/magic/start` `{email}` | — | 202 always; mails a one-time link and a one-time code (15 min), and sets the `orrery_signin` cookie that binds both to this browser |
| GET | `/auth/magic/verify?token` | — | consumes once → cookie, 303; reused/expired → 400 `link_used_or_expired` |
| POST | `/auth/magic/code` `{code}` | `orrery_signin` cookie | the code in the mail, `ABCD-EFGH` (letters without I and O, digits without 0 and 1; case, spaces and `-` ignored) → 200 `{signed_in: true}` and the same cookie as the link. For an app whose cookies a mail link does not share (a Home Screen app on iPhone). 400 `code_wrong_or_expired` for a wrong, used or expired code and for another browser alike. Five wrong tries end a mail's code (its link still works); ten tries in 15 min for one address → 429 `rate_limited`; `CLOUD_RATE_LIMIT` applies too |
| POST | `/auth/logout` | person | revokes the current token (from a browser also its web-chat and relay-ticket tokens), clears the cookie; the relay closes their sockets (`/revoke {token_hash}`) |
| GET | `/me` | person | account + scope |
| GET / DELETE | `/tokens`, `/tokens/:id` | person | list / revoke web, client and node tokens; a revoke also closes the token's relay sockets (`/revoke {token_hash}`) |
| DELETE | `/account` `{confirm}` | web (cookie + `X-CSRF-Token`; a client token → 403) | close the account: `confirm` is its email (any case; the GitHub login when it has none) or 400 `confirm_mismatch`; 409 `instance_creating` while a server is being created. Cancels the subscriptions, deletes every server through the provider (best effort: each failure logged and listed in `failures` with the provider's words), revokes every token and closes the account's relay sockets (`/revoke {account_id}`), deletes the account row and with it machines, sessions, logs, config, the vault key, SSH keys, push subscriptions and billing lines; one `audit` log line (ids and counts). 200 `{closed, destroyed: {instances, instances_destroyed, subscriptions_cancelled, machines, sessions, session_logs, tokens, config_keys, vault_keys, ssh_keys, push_subscriptions}, failures, kept}` and the cookie cleared |
| POST | `/pair/start` `{kind, name, os?, public_key?}` | — | `device_code`, `user_code` (`ABCD-EFGH`), `verification_uri`, `interval` 5, `expires_in` 600. Nodes send their ed25519 public key |
| GET | `/pair/code/:user_code` | web | what is being paired: `{kind, name, os, status, expires_at, started_at, source_ip}` — `source_ip` is the address that called `/pair/start` (the last `X-Forwarded-For` hop behind a trusted proxy), `null` when unknown |
| POST | `/pair/approve`, `/pair/deny` `{user_code}` | web | |
| POST | `/pair/poll` `{device_code}` | — | RFC 8628 errors (`authorization_pending`, `slow_down`, `access_denied`, `expired_token`, `invalid_grant`); once approved: client token, or node token + new `machine_id` |
| GET | `/node/auth/challenge` | — | `{nonce, expires_in: 60}`: a single-use sign-in challenge (rate-limited with `/node/auth`) |
| POST | `/node/auth` `{machine_id, timestamp, nonce, signature}` (+ optional bearer: the node token it holds) | — | signature by the paired key over `orrery-node-auth:v2:<nonce>:<machine_id>:<timestamp>`; the nonce is spent once and lives 60 s (else 401 "challenge is unknown, already used or older than 60 s"); timestamp ±5 min (else 400 `clock_skew` "check the machine clock"). Answers `{access_token, rotated}`: the presented token while it is valid for this machine (`rotated: false`), else a new one that revokes every other node token of the machine. **Deprecated, accepted until the next release:** no `nonce`, signing `orrery-node-auth:<machine_id>:<timestamp>`; each such signature works once, the answer carries a `warning` |
| POST | `/node/register` `{name?, os?, size?, node_version?, repos?}` | node | describe the machine (`kind` is fixed by how it joined) |
| POST | `/node/heartbeat` `{sessions:[{id, title?, repo?, branch?, agent?, state, needs_you?}], extensions?:[{id, version, source}], overrides?:["providers.default"], local_changes?:[{key, kind, shown, secret, origin}]}` | node | presence + session summary (fields the node omits keep what a web start wrote); `overrides`: delivered keys the machine's own layer keeps (names only; absent keeps the last report), served as `overrides` on the machine; `local_changes` (plan 11): replaces the machine's set, a secret only as `••••`+last 4 (else 400), `origin: "flow"` answered Sync to Cloud on its own (and the node hinted); `pending_commands` in the answer; first one makes a joining instance `ready` |
| GET | `/node/config` | node | merged `config.toml` (user layer, then machine layer), secrets decrypted, `no-store`; audited; `X-Config-Version`. With `Accept: application/json` (q ≥ TOML's): `{config, answers: {upload, use_cloud}, secrets, version}` |
| POST | `/node/config/upload` `{keys: {"<dotted>": <value> \| null}}` | node | only keys the person answered Sync to Cloud (else 409 `not_answered`); secrets sealed; account layer (removes this machine's own copy) or machine layer per the answer's scope; `null` deletes; clears the changes; hints every machine (account) or this one; audited in `config_uploads` |
| GET | `/machines/:id/changes` | person | `{machine_id, changes: [{key, kind, shown, secret, origin: "join"\|"hand"\|"flow", cloud, seen_at}]}`: waiting local changes; `cloud` is Cloud's value (masked when secret), null when Cloud has none |
| POST | `/machines/:id/changes/resolve` `{upload?: [key], use_cloud?: [key], scope?: "account"\|"machine"}` | person | stores the answers, hints the machine (`config`, no values); `{machine_id, changes}` still waiting. 404 `no_such_change`, 400 `two_answers`/`bad_scope`/`empty_answer` |
| POST | `/node/notify` `{session_id, kind?}` | node | push `needs`/`done`/`failed` to the account's subscriptions (ids only) |
| GET | `/machines`, `/machines/:id` | person | presence `online`/`offline`/`needs`, OS, size, repos, sessions, instance price, `provider` (its `providers.default` in effect, or null) |
| DELETE | `/machines/:id` | person | remove + revoke its tokens + close its relay sockets (`/revoke {machine_id}`); an instance's `default` machine → 409 `is_instance` (destroy it instead); another machine of an instance queues `remove_home {name}` to its `default` |
| GET | `/sessions` | person | session summaries across machines, each with `metrics` |
| POST | `/node/sessions/:id/lease` `{epoch: int\|null, restart?, ttl_secs: 10-600, title?}` | node | the session's one writer, by compare-and-swap on Cloud's clock → `{session_id, machine_id, epoch, expires_at, next_seq}`; 409 `stale_epoch {epoch, machine_id}` (another machine took it), 409 `lease_held {machine_id, expires_at}`, 410 `session_deleted` (decision 0013; see "Sessions kept in Cloud") |
| POST | `/node/sessions/:id/entries` `{epoch, fork?, entries: [{seq, kind, key, hash, body, blobs?}]}` | node | strict order, idempotent replay → `{stored, next_seq, fork}`; 409 `gap {expected}`, `stale_epoch`, `hash_mismatch {seq}`, `missing_blob {hash}`, `no_lease`; 410 `session_deleted` |
| PUT | `/node/sessions/:id/blobs/:hash` (raw bytes) | node | 204; the path is the SHA-256 hex of the body (else 400 `hash_mismatch`); before the entry naming it |
| GET | `/sessions/kept` | person | every kept session, its machine's `presence` (offline ones too, with `offline_since`), lease, `last {epoch, seq}`, `unsynced` (the node's last reported backlog) and `forks` ("unsynced work from <machine>") |
| GET | `/sessions/:id/log?after=<epoch>,<seq>&limit=1-1000&fork=<machine>,<epoch>` | person | the log (or one fork), decrypted, a page at a time; `next` is the cursor while more remain |
| GET | `/sessions/:id/blobs/:hash` | person | the blob's bytes |
| DELETE | `/sessions/:id` | person | 204; deletes its rows and tombstones it (its node gets 410) |
| POST | `/sessions/:id/handoff` `{to, untracked?: "include"\|"skip", client?}` | person | move a kept session to another machine of the account (decision 0014; see "Handoffs") → 201 the job; 404 `not_kept`, `no_machine`; 409 `same_machine`, `handoff_open`, `source_offline {expires_at}` (offline, its lease still running), `ambiguous_machine` |
| GET | `/sessions/:id/handoff` | person | the session's latest move: `state` (`asked` → `ready` → `claimed` → `done`, or `failed`), `step` (the line to show), `code`, `error`, `detail.files` |
| GET | `/node/machines` | node | the account's machines (`id`, `name`, `presence`, `this`, `kind`, `host_id`), computers and instances alike, for a node's `/handoff` picker |
| POST | `/node/sessions/:id/handoff` `{to, untracked?, by?}` | node | the lease holder moves a session one of its clients asked to move (`session.handoff`, `/handoff`) → 201 the job; 409 `not_holder` |
| GET | `/node/handoffs` | node | what this machine has to do: jobs it is the source of in `asked`, the target of in `ready` |
| GET | `/node/handoffs/:id` | node | one job, for its source or target |
| POST | `/node/handoffs/:id/progress` `{step}` | node | 204; the step a person reads |
| PUT/GET | `/node/handoffs/:id/bundle` | node | the source stores its `git bundle` (sealed with the session key; 400 `not_a_bundle`); the target reads it once it claimed |
| POST | `/node/handoffs/:id/ready` `{via: "bundle"\|"ref", last_seq, meta}` | node | the source agreed: 409 `not_synced {expected}` until Cloud holds its whole log, `no_bundle` |
| POST | `/node/handoffs/:id/refuse` · `/fail` `{code, message, detail?}` | node | the source refuses, or the target fails its claim; a claimed job's lease goes back to the source |
| POST | `/node/handoffs/:id/claim` | node | the target claims: the bundle must open, then the lease moves `(src, e)` → `(tgt, e+1)` → the job with `epoch`, `next_seq` |
| POST | `/node/handoffs/:id/done` | node | the target holds the session; the bundle is deleted |
| PUT/GET | `/node/sessions/:id/snapshot` (`?meta=<json>` on PUT) | node | a hibernated session's workspace bundle (plan 13): the lease holder keeps it (sealed with the session key; the latest replaces the one before; 400 `not_a_bundle`, `bad_meta` without its `snapshot` commit; 409 `not_holder`), any machine of the account reads it; deleted with the session |
| GET | `/node/sessions/:id/log?after=&limit=` | node | the kept log, for the machine holding the lease (a target, after its claim) |
| GET | `/sessions/:machine/:session/metrics` | person | turns, tokens, cost, `duration_s`, `idle_s`, the container's CPU and memory, `last_error` (from the heartbeat) |
| GET | `/sessions/:machine/:session/logs?since=<seq>` | person | the stored log tail (500 lines) after `since`; asks the node for newer lines with a `logs` command (see below) |
| POST | `/machines/:id/extensions/install` `{source}` | person | "Install from a source": 202 `{id, state: "pending", woken}`; the node runs `orrery install <source>` (no `--yes`: capability requests are denied by default). 409 `machine_offline`; 400 `bad_source` (empty, too long, starts with `-`) or `source_has_credentials` (`https://user:token@…`) |
| GET | `/machines/:id/commands/:cid` | person | a command as it goes: `state` (`pending` → `running` → `done`/`failed`), `failure`, `progress` (the node's last 200 lines); a started install not done in 15 min fails |
| GET | `/node/commands` | node | pending commands: `start_session` (with `prompt`), `stop_session`, `restart`, `logs {since}`, `install_extension {source}` |
| POST | `/node/commands/:id/progress` `{lines}` | node | the command started (`running`, no longer handed out) and its next lines of output |
| POST | `/node/commands/:id/ack` `{ok, error?, logs?, extensions?}` | node | done or why not; a `logs` ack carries `{lines: [{seq, at, level, source, text}]}`; an install's ack carries the node's inventory after it, stored as the machine's `extensions` |
| GET / PUT | `/config` `{key, value, secret?}` | person | user layer; secrets masked (`••••wxyz`), never returned; saving a provider while `providers.default` is unset sets it to that provider (decision 0012 §6); of `cloud.*` only `cloud.retention.days` (whole days, 1–3650; user layer only, else 400 `user_layer_only`), of `profiles.*` only `profiles.default` (a profile name) |
| DELETE | `/config/keys/:key` | person | |
| GET / PUT | `/machines/:id/config` | person | machine layer + `merged_toml` (masked) |
| DELETE | `/machines/:id/config/keys/:key` | person | |
| GET | `/config/deliveries` | person | audit: which machine got which secret key names, when; `uploads`: which machine sent which (secret) key names to which layer |
| GET | `/instances/sizes` | — | The size catalogue (`CLOUD_SIZES`, built in: Small/Medium/Large = Hetzner `cx23`/`cx33`/`cx43`): `id`, `server_type`, specs, `[node]` limits, provider + fee + total, EUR cents; regions |
| POST | `/instances` `{name, size, region?}` | person | 202; billing item first, then provisioning in the background |
| GET | `/instances[?all=true]`, `/instances/:id` | person | state, price, steps |
| POST | `/instances/:id/power-off`, `/power-on` | person | `ready` ⇄ `off` (billing continues: the provider bills stopped servers); power-on is refused with 402 `past_due` or `subscription_ended` while nobody pays for it |
| DELETE | `/instances/:id` | person | delete server, remove machine, revoke node tokens and close its relay sockets (`/revoke {machine_id}`), end billing |
| POST | `/instances/join` `{join_token, public_key, os?, node_version?, fingerprint?}` | one-time token | node token for the instance's `default` machine, `machine_name`, `resolution` (a rebuild takes the machine over) |
| POST | `/instances/:id/machines` `{name}` | person | Add a machine (decision 0026): 202 `{machine_id: null, pending_command_id}`; queues `add_home {name, join_token}` to the instance's `default` machine (instance `ready`, else 409 `bad_state`; 409 `name_taken`) |
| POST | `/machines/join-token` `{name?, take_over?}` | person | `{join_token, cloud_url, relay_url, expires_at}`: one use, 10 min, audited (the desktop app's "Use this computer") |
| POST | `/machines/join` `{join_token, public_key, os?, node_version?, name?, fingerprint?}` | one-time token | `{access_token, scope: "node", account_id, machine_id, machine_name, resolution}` |
| GET | `/hosts` | person | `{hosts: [{id, kind, name, instance_id, power: "on"\|"off"\|null, machines: [<as GET /machines>]}]}` |
| PUT | `/machines/:id/limits` `{cpu?, memory_mb?}` | person | the machine's cap within its host's limits (both absent: none) → the machine, with `cap` |
| POST | `/sessions/:id/continue` | person | `{action: "attach"\|"powering_on"\|"start_node", machine_id, instance_id?, command?}`: an instance that is off is powered on |
| POST | `/node/config/push` `{changes: [{key, value \| null, origin: "hand"\|"flow"\|"join", seen_at?}]}` | node | last write wins in receive order (decision 0022): the key's layer for this machine (its machine layer if set there, else the account's), `null` deletes, secrets sealed → `{applied, skipped: [{key, error, message}], version}`; hints every machine it reaches |
| GET | `/config/history?key=&machine=` | person | `{entries: [{id, version, layer, machine_id, key, prev, new, secret, origin, by_machine_id, by_client, at}]}` newest first (secrets masked) |
| POST | `/config/history/:id/restore` | person | writes the entry's previous value back (or removes a key it added) as a new write, origin `restore` → `{restored, removed, version}` |
| GET | `/events` | person (cookie or bearer, never the query) | Server-Sent Events (decision 0024): `id: <seq>`, `event: machine\|host\|session\|lease\|config\|reset`, `data: {ids…, version}`; `Last-Event-ID` replays the last 1000, an older or unknown id gets `reset`; `: ping` every 20 s |
| GET | `/audit?limit=&before=&format=jsonl` | person | the audit log, newest first: `{entries, next}`, or all of it as JSON Lines ([`../README.md`](../README.md#audit-log)); 400 `bad_format` |
| GET | `/billing` | person | live line items, `total_cents`, `next_invoice_date` (1st of next month, UTC) |
| POST | `/relay/presence` `{machine_id, online, at?, relay_id?, internal_url?}` | relay | presence change; a pooled replica names itself (plan 13): the latest to say online holds the machine, an offline from another or an older `at` (unix ms) from the same is ignored; `{presence, replaced}` (`replaced`: the internal URL of the replica that held it before) |
| POST | `/relay/locate` `{machine_id}` | relay | `{account_id, online, relay_id, internal_url}`: which replica holds the machine; `404` none such. Hints go to that replica first, revokes of a token or account to every replica holding a machine and the Service |
| POST | `/relay/verify` `{token}` | relay | `{account_id, user_id, scope, machine_id, public_key}` of a node or client token (`public_key`: a node's paired key, for the relay's challenge; `user_id`: the person, stamped as `user` on a relayed `Hello`, absent for a node) |
| POST | `/relay/notify` `{machine_id, session_id, kind?}` | relay | push, for when nobody is watching |
| POST | `/relay/ticket` `{machine_id, session_id?}` | person | a client token for the relay, 60 s, that opens that machine (and session) only and reaches no API route: `{ticket, expires_in, attach_ws_url}` |
| GET / POST | `/push/subscriptions` `{endpoint, keys:{p256dh, auth}}` | person | Web Push subscriptions |
| DELETE | `/push/subscriptions/:id` | person | |

Outside `/api/v1`: `GET /legal/terms`, `/legal/privacy`, `/legal/refunds` (the texts in
[`docs/legal/`](../../docs/legal), compiled in and rendered to HTML on the web app's colours; the
"DRAFT — not confirmed" banner shows while a file carries it; another name → 404), `GET /healthz`, `GET /readyz`, and `GET /metrics` (Prometheus text, a bearer equal
to `CLOUD_METRICS_TOKEN` or loopback that no proxy forwarded; series listed in
[`../README.md`](../README.md#monitoring)).

### Session metrics and logs

**Metrics** ride the heartbeat: a session report may carry `tokens`, `cost_usd`, `ctx_pct`
(0–100, served on `/sessions` as it came; absent keeps the last) and `metrics {turns, started_at, last_activity_at, cpu_pct, mem_bytes, mem_limit_bytes, last_error}`
(unknown keys dropped, `last_error` cut to 500 characters, a report without `metrics` keeps the last).
**Logs** use the node command channel, like a restart: `GET …/logs` queues `logs {since}` (at most
every 2 s, never two pending, not again for 60 s after the node refused one) and hints the relay; the
node acks with the lines after `since` from its ring (node events, a container's setup output and the
stderr of its `orrery serve`). The server keeps the last 500 lines per session and drops them with
the session's row. A node too old to know `logs` refuses it, and `note` says so.

### Instance states

`creating` (server requested) → `installing` (server running; cloud-init installs Docker and
`orrery`, pulls the universal image) → `joining` (node used its one-time token) → `ready` (first
heartbeat). Provider error or no start within `provision_max_polls` → `failed`: the server is deleted
and billing stops. `DELETE` → `destroyed` from any state.

Provisioning is a job (`jobs`, below): `POST /instances` starts it at once on the replica that took
the request, and if that process dies, another replica (or the same one restarted) claims it when
its lease runs out and resumes. Every provider resource carries `orrery-instance=<id>` and
`orrery-cloud=<host of CLOUD_BASE_URL>`; a resumed run adopts the firewall and server an earlier run
made but never recorded (no second server), and makes a fresh join token only for a server it makes
itself. A provision claimed more than five times fails the instance.

cloud-init: makes `/etc/machine-id` anew (a cloned image is a new host, decision 0025 §4; no node key
is ever in the image or the user data), `ufw` denies all inbound (decision 0008), writes
`/etc/orrery/join.env` (root, 0600), `/var/lib/orrery/homes/default/.orrery/config.toml`
(`[node] sessions = "container"`, `image = <CLOUD_IMAGE>`) and the templated unit
`orrery-node@.service` (`HOME=/var/lib/orrery/homes/%i`; a home holding a `join.env` joins with it
first), `docker pull`s the image, installs `orrery` (`curl -fsSL $CLOUD_INSTALL_URL | sh`), joins
`default` (`ORRERY_NO_AUTOSTART=1 orrery node join --env-file /etc/orrery/join.env`), shreds the file
and enables `orrery-node@default`. Add a machine (`add_home`) makes another home and its unit.

### Machine identity (plan 14, decisions 0025, 0026)

Every join (`/pair/start` + `/pair/poll` for a node, `/instances/join`, `/machines/join`) sends
`fingerprint: {host, home}` (hex SHA-256 of the OS machine id and of the node home's path; Cloud
salts each with the account before storing) and answers `resolution`: `same` (the key is enrolled:
that machine, a new node token, the name updated), `took_over` (a new key from the home of an offline
machine: its key swapped, old tokens revoked; needs `take_over: true` on `/pair/approve` (offered as
`take_over: {machine_id, machine_name}` on `GET /pair/code/:code`), a join token issued with
`take_over`, the instance's own home, or `CLOUD_DEV=1`), or `new` (on the host its fingerprint names;
a second machine there is `"<host> (<join name>)"`, else `"<host> (2)"`). `(account, public_key)` is
unique. A heartbeat's `fingerprint` from another host while the machine is online → 409 `key_in_use`;
the relay refuses a second live node socket for one machine the same way.

### Sessions kept in Cloud (decision 0013)

A joined node replicates each host session's log (its `turns`, `entries` and `events`, one Cloud
entry per local row) over its own channel; the relay is not involved. The contract, with the node's
outbox and the read cursor, is in [`docs/plans/12`](../../docs/plans/12-sessions-in-cloud-and-handoff.md#wire).
Content is sealed under the account's **session key** (AES-256-GCM, its own random key wrapped by
`CLOUD_MASTER_KEY`, separate from the vault's and re-wrapped by `rotate-key`); titles, ids, seqs
and the lease stay plaintext. Closing the account deletes the key with every row. A session untouched
for longer than the account's `cloud.retention.days` (user layer; unset keeps it) is deleted by an
hourly sweep.

### Handoffs (decision 0014)

A move is a durable job in `handoffs` (migration `0014_handoffs`): `asked` (the source agrees: it
finishes the turn, refuses secrets / files over 100 MB / dirty submodules / LFS, pushes its whole
log, stores its workspace as a `git bundle base..snapshot`) → `ready` → `claimed` (Cloud checked the
bundle opens and moved the lease to the target at `epoch + 1`; the source never releases it) →
`done`. Every route, and a 15 s loop, fails a job past its deadline (`asked` 600 s, `ready` 300 s,
`claimed` 300 s); a claimed one's lease goes back to the source at `epoch + 2`, so nothing the
target sent is taken for the source's. The source's lease renewal is answered `409 handing_off`
while the target claims and `409 handed_off` once it is done (stop, not fork). Only the account's
person asks (a web session or a client token); an offline source is taken over only once its lease
ran out, and then the log moves without the workspace (`via = "none"`), or with the snapshot Cloud
keeps of a hibernated session (`via = "snapshot"`, table `session_snapshots`, migration `0018`). Each move is an audit line
(`target: "audit"`) and a `handoff` entry in the session's log. The bundle is sealed with the
session key and deleted once the move is done.

## Config sync and the vault (decision 0007)

Keys are dotted `config.toml` paths under `providers`, `extensions`, `agents`, `permissions`
(`providers.anthropic.apiKey`, `extensions.git.enabled`, `permissions.push`). `permissions.shell|network|commit|push|pr`
take `"allow"`, `"ask"` or `"deny"` (the harness reads them, decision 0047 §10); `permissions.allow|ask|deny` take a
list of rules. Values are any JSON
that maps to TOML. A key is secret when `secret: true` or its last segment is `apiKey`, `token`,
`secret`, `password`, … ; `"$VAR"` values stay plain references (harness decision 0003).

Envelope encryption: each account has a random 256-bit data key, stored wrapped by AES-256-GCM
under a key derived from `CLOUD_MASTER_KEY` with HKDF-SHA256 (salt = account id). Each secret is
sealed with the data key, the account, layer and key name bound as associated data.

## Storage

SQLite (one node, self-host, dev, tests) or Postgres (a control plane of several replicas, plan
13), by `CLOUD_DATABASE_URL`. Migrations are applied at start and recorded in `_migrations`:
`migrations/*.sql` for SQLite, `migrations/postgres/*.sql` for Postgres (the same schema: BIGINT,
BYTEA, and CHECKs widened in place where SQLite rebuilds a table; replicas take an advisory lock to
migrate one at a time). `0004_node_auth` adds the sign-in challenges and revokes duplicate node
tokens (each machine keeps the one it used last).

One query layer for both (`src/sql.rs`): the routes keep rusqlite's API (`params!`, `?N`,
`query_row`, `rusqlite::Error`), and on Postgres each statement is translated (`?N` → `$N`,
`json_each`/`json_extract` → `json_array_elements_text`/`#>>`), prepared once per connection, and a
parameter Postgres cannot type from the query alone is typed from its value. Why not `sqlx` for
both: it cannot join this workspace (its `libsqlite3-sys` range conflicts with `rusqlite` 0.40's,
`links = "sqlite3"`), and rewriting ~350 queries for a second API buys nothing; `tokio-postgres`
under the same API keeps every query written once. Queries are written in the dialect both take
(`ON CONFLICT … DO NOTHING`, not `INSERT OR IGNORE`; a column in an upsert's `SET` named with its
table).

**Concurrency.** On SQLite one connection sits behind a mutex: every `Db::call` runs alone. On
Postgres every `Db::call` is one `SERIALIZABLE` transaction, run again on a serialization failure
(the closure only touches the database), and `conn.transaction()` inside it is a savepoint. So the
calls behave as if they ran one at a time across replicas, which is what the session lease CAS
(`UPDATE … WHERE epoch = ?`), the handoff state machine, the outbox upserts and relay presence
(latest wins) were written against. A call whose statement failed while the closure carried on
returns `500` rather than report a write Postgres threw away. The connection has no TLS of its own:
Postgres sits in the cluster or on a private network.

**Jobs** (`src/jobs.rs`, migration `0017_jobs`): background work is a row named by `kind` and
`label` — `provision`/<instance id>, and the periodic `sweep.handoffs` (15 s), `sweep.retention`
(hourly: kept sessions and audit rows), `sweep.unpaid` (10 min, `src/unpaid.rs`) and `reconcile` (5 min). A runner claims a due job (`owner`, `lease_until`, 60 s, renewed
while it runs; on Postgres `FOR UPDATE SKIP LOCKED`, on SQLite the one process, which takes back
the leases of the process before it at start). A lease that ran out is claimed again: the work
resumes elsewhere. `reconcile` gives a provision stuck in `creating` its job back, and deletes a
labelled server or firewall that no instance owns (the row is gone, `destroyed` or `failed`, or
records another id); a `creating` instance's resources are its provision's to adopt.

**Moving to Postgres** (once, the server stopped):

```bash
orrery-cloud migrate-to-postgres --from /data/orrery-cloud.db --to postgres://orrery:pw@db:5432/orrery
```

brings both stores to the latest migration, copies every table parents first in one Postgres
transaction, checks each table's row count on both sides, and refuses a target that already has
rows. Then set `CLOUD_DATABASE_URL` to the Postgres URL.

**Tests on Postgres:** the suites run on SQLite by default. With
`CLOUD_TEST_DATABASE_URL=postgres://postgres:pw@127.0.0.1:55432/postgres` every `TestApp` takes a
fresh schema of that Postgres instead, and `tests/postgres.rs` (two replicas losing no update, one
claim winning, the export) runs; without it, it skips.

```bash
docker run -d --rm -p 55432:5432 -e POSTGRES_PASSWORD=pw postgres:16
CLOUD_TEST_DATABASE_URL=postgres://postgres:pw@127.0.0.1:55432/postgres \
  cargo test -p orrery-cloud --test api --test sessions_sync --test handoffs --test jobs --test postgres
```

## Outside services

All behind traits in `src/integrations.rs` and `src/provider.rs`; tests use the mocks in
`src/testing.rs`, no network.

| Service | Trait | Running | Tests |
|---|---|---|---|
| GitHub OAuth | `GitHubOAuth` | `GitHubWeb` (reqwest) | `MockGitHub` |
| Mail | `Mailer` | `LogMailer` | `MemoryMailer` |
| Web Push | `PushSender` | `LogPush` | `MemoryPush` |
| Billing (Stripe-shaped) | `BillingProvider` | `MockBilling` (records only) | `MockBilling` |
| VPS | `CloudProvider` | `Hetzner` (API v1) | `MockProvider` |

### Rehearsals against protocol-faithful fakes

Two tests talk HTTP to stand-ins that answer as the real service does, rather than to mocks:

- **Stripe on [`stripe/stripe-mock`](https://github.com/stripe/stripe-mock)** (Stripe's OpenAPI spec:
  every parameter validated, real object shapes). Ignored by default:

  ```bash
  docker run --rm -p 12111:12111 stripe/stripe-mock
  STRIPE_MOCK_URL=http://127.0.0.1:12111 cargo test -p orrery-cloud --test production stripe_mock_ -- --ignored
  ```

  It runs every call `stripe.rs` makes (customer, Checkout in setup mode, default payment method,
  a subscription by price id and by inline `price_data`, cancel with proration), then the API flow:
  card required → Checkout → `payment_method.attached` (stripe-mock's own event and payment-method
  fixtures, signed with the test secret) → a subscription per instance → cancelled on destroy →
  `invoice.payment_failed` / `invoice.paid` → `customer.subscription.deleted`. What it found:
  Checkout refused `payment_method_types` (Stripe's current API); the session now relies on the
  account's payment methods and names the currency. stripe-mock keeps no state: idempotency keys are
  sent (the wiremock test checks them) but not replayed.
- **Hetzner on the fake Hetzner** (`fake_hetzner_answers_the_real_client_and_the_provisioner`, not
  ignored, no Docker): the real `Hetzner` client and provisioner against the fake's routes (auth,
  32 KiB user data, rule shapes, firewall `resource_in_use` until a deleted server lets go).
  With Docker, `stack.py up --fake-cloud` + `walkthrough.py instance` boot the user data for real:
  [`docs/stack-walkthrough.md`](../../docs/stack-walkthrough.md) "Instance rehearsal". Without Docker,
  `stack.py up --fake-cloud --fake-boot wsl:<throwaway distro>` boots each server as a systemd-nspawn
  machine of Ubuntu's cloud image inside that distro (`FAKE_HETZNER_BOOT=wsl:<distro>`,
  `src/fake_hetzner_wsl.sh`): "Instance rehearsal on WSL".
