# Security: threat model

What the platform protects, from whom, how, and what is still open. Scope: the first release
(decisions [0005](decisions/0005-instances-and-pricing.md), [0006](decisions/0006-sessions-in-containers.md),
[0007](decisions/0007-providers-configured-centrally.md), [0008](decisions/0008-sign-in-network-relay.md)).
Cites are `path:line` at the time of writing (2026-10-13); line numbers drift, the function names
next to them do not. Operating procedures (rotation, backups, incidents) are in
[`operations.md`](operations.md).

Paths below are short: `server/` is `cloud/server/src/`, `relay/` is
`harness/core/crates/orrery-relay/src/`, `transport/` is `harness/core/crates/orrery-transport/src/`,
`runner/` is `harness/core/crates/orrery-runner/src/`, `cli/` is `harness/core/crates/orrery-cli/src/cmd/`.

## 1 · What is worth stealing

| Asset | Where it lives | Who may hold it |
|---|---|---|
| Provider keys and other secrets (vault) | SQLite, sealed per account; decrypted, the node's `~/.orrery/config.toml` (0600); in a container session, the environment of its `serve` process only (§2.6) | the control plane; a node of that account, at delivery; a container session, the keys of the provider it uses and no other |
| `CLOUD_MASTER_KEY` | the cloud's environment | the operator only |
| Node token + node key pair | `~/.orrery/node/` on each machine; the token's hash in the cloud | that machine |
| Client tokens (TUI, desktop app, phone) | `~/.orrery/cloud.json`, the desktop app's `cloud/sign-in.json`; hash in the cloud | that device |
| Web session cookie | the browser | that browser |
| Session content (prompts, code, tool output) | the node; in transit through the relay | the account's clients |
| `RELAY_TOKEN` | the cloud's and every relay's environment | the operator |
| Instance join token | cloud-init user data, `/etc/orrery/join.env` until joined | one instance, once |
| Release binaries | `kouji-dev/orrery-releases`, `ghcr.io/kouji-dev/orrery-relay` | everyone (public), written by CI only |

## 2 · Threats and mitigations

### 2.1 Node tokens

**Threat.** A stolen node token impersonates a machine: it receives the account's configuration
and secrets (`/node/config`), reports fake presence, and could be offered to the relay as that machine.

**Mitigations.**
- Tokens are 256-bit random with a scope prefix (`ocn_` for nodes); only the SHA-256 is stored —
  `server/auth.rs:9`, `server/crypto.rs:39-49`. A database leak yields no usable token.
- Scope gates: a node token reaches `/node/*` only — `server/auth.rs:195,209,227`.
- The relay requires the token **and** an Ed25519 signature over a fresh 32-byte challenge with the
  key paired at join — `relay/server.rs:345-371` (token), `relay/server.rs:374-437` (challenge).
  A token alone does not get a node socket.
- Node sign-in to the cloud signs a single-use, 60 s nonce from `GET /node/auth/challenge` with the
  machine id and timestamp (`orrery-node-auth:v2:<nonce>:<machine_id>:<timestamp>`) —
  `server/routes/machines.rs:523-557` (challenge), `:576-671` (sign-in); the nonce is deleted on use
  (`:640`), so a captured signature does not replay; a clock off by more than 300 s is told to
  "check the machine clock" (`:583`). The pre-nonce form is accepted for one release only, and each
  of its signatures once (`node_auth_seen`, `:646`). Client: `orrery-cli/src/cmd/cloud.rs:589`.
  That record hashes the decoded signature bytes, so one signature in the other base64 alphabet is
  the same signature (review L2, fixed 2026-10-13; `server/routes/machines.rs:632`). Test: `api`
  `node_auth_keeps_one_token_per_machine_and_legacy_once`.
- Shared secrets (`RELAY_TOKEN`, the metrics token, CSRF, sign-in nonces, Stripe signatures) are
  compared as SHA-256 digests in constant time, so not even their length leaks (review I3, fixed
  2026-10-13; `server/crypto.rs:53` `ct_eq`). Test: `crypto::tests::ct_eq_compares_content_of_any_length`.
- One live node token per machine: a sign-in answers the token the node presents while it is
  valid, else a new one that revokes the machine's others — `server/auth.rs:110`; migration
  `0004_node_auth.sql` revoked the duplicates earlier sign-ins left.
- The key file is created `create_new`, mode 0600 — `transport/auth.rs:242-258`; on Windows it relies
  on the profile ACL.
- Removing a machine revokes all its tokens — `server/routes/machines.rs:273-279`.
- Every secret delivery is audited (`config_deliveries`) — `server/routes/config.rs:604-607`, listed at `:539-546`.

- Node tokens are long-lived by decision (a machine must not sign itself out), and revoked with
  their machine (above); an expired or revoked one is refused at `/node/*` and at the relay.

**Open.** Node tokens have no TTL and are not rotated (by choice, see above); node-issued (local)
tokens never expire (`transport/auth.rs:23-26`). Closed 2026-10-13: sign-in nonce and one token per
machine (above).

### 2.2 Client tokens and web sessions

**Threat.** A stolen client token reaches every machine and session of the account through the
relay; a stolen cookie is the whole account.

**Mitigations.**
- Same storage as node tokens (hash only, scope prefix `occ_`/`ocw_`), revoked or expired tokens
  refused — `server/auth.rs:65-121`.
- The session cookie is `HttpOnly; SameSite=Lax`, 30 days — `server/auth.rs:22,263,273`; `Secure`
  only when the base URL is https (`server/config.rs:179`, warned at `server/main.rs:188`).
- Device-code pairing: 10-minute codes, hashed, consumed once, 5 s poll with `slow_down` —
  `server/routes/pair.rs:22-23,75-88,248-266`; the paired public key is validated (`:34-38`).
  The approval page shows where and when the request started (review I1, fixed 2026-10-13):
  `POST /pair/start` stores the caller's address (`source_ip`, migration `0007_pair_source.sql`;
  `server/routes/pair.rs:86`, `server/web.rs:438` `source_ip`: the socket's peer, or the last
  `X-Forwarded-For` hop only behind a trusted proxy, IPv4-mapped read as IPv4, `null` when unknown),
  the lookup answers it with `started_at` (`server/routes/pair.rs:150-160`), and `/pair` draws "From
  <ip>, <n> ago" above Approve (`web/src/app/pages/pair.page.ts`). `os` is capped at 64 printable
  characters like the heartbeat's fields (review I8, `:66`). Tests: `api`
  `pairing_flow_node_and_client`, `pair_source_ip_shown_on_approval`; web e2e `pair.spec.ts`.
- Magic links: 15 minutes, hashed, one use, same answer whether the address exists —
  `server/routes/account.rs:22,233-242,274-283,199-205`. GitHub OAuth `state` used once (`:95-98`).
- Sign-in is bound to the browser that started it (login CSRF; review M3, fixed 2026-10-13). A
  magic-link start sets `orrery_signin`, a random nonce (`HttpOnly; SameSite=Lax;
  Path=/api/v1/auth/magic`, 15 min, the same nonce kept across starts in one browser), and the
  link's row holds its hash (`server/routes/account.rs:279-306,315`,
  `migrations/0005_signin_binding.sql`); verify requires it (`:387`): opened in another browser the
  link lands on `/sign-in?error=link_other_browser` ("open this link in the browser you started
  from"), creates no account and stays unused. The `202 {sent, expires_in}` answer is unchanged.
  GitHub's `state` is bound the same way by `orrery_oauth_state` (`:37-47,137-145`). Tests: `api`
  `magic_link_is_bound_to_the_browser_that_asked`, `magic_link_issue_and_consume_once`.
- Opening a magic link spends nothing (review I2, fixed 2026-10-13): `GET /auth/magic/verify`
  answers, in the browser that asked, a page naming the account with one "Sign in" button
  (`server/routes/account.rs:442` `confirm_page`, `:488` `magic_verify_page`; `no-store`,
  `Referrer-Policy: no-referrer`, a CSP allowing only its inline style and a same-origin form); the
  button's form `POST` spends the link and signs in (`:511` `magic_verify`). A mail scanner's fetch
  therefore spends nothing. The form needs no `X-CSRF-Token` (`server/web.rs:555`): the
  `SameSite=Lax` `orrery_signin` nonce already binds it to the browser, and a cross-site form cannot
  present it. The `202` start answer is unchanged. Test: `api`
  `magic_link_get_shows_a_page_and_only_the_post_signs_in`; e2e `real-stack.spec.ts` and
  `scripts/stack/stack.py` (`sign_in`) click / post the button.
- Rate limits, per process, token buckets holding a minute's worth — `server/web.rs:565-647`
  (`rate_limit`), `:818-895` (`RateLimiter`): sign-in, pairing codes, node auth and joins 20/min per
  address (`CLOUD_RATE_LIMIT`; magic-link start **and** verify, `:434-451` `limited`); `/pair/poll`
  and `/relay/ticket` 60/min per address (`CLOUD_POLL_RATE_LIMIT`); every write under `/api`
  600/min per address and 300/min per token (`CLOUD_WRITE_RATE_LIMIT_IP` / `_TOKEN`; the token keyed
  by a digest; `RELAY_TOKEN` calls exempt, so `/relay/verify` from anyone else is per address).
  Over one: `429 rate_limited` with `Retry-After` naming the setting; counted in `/metrics`
  (`orrery_cloud_limited_total`, `server/metrics.rs:72,124-142`). The address is the peer, or the
  last `X-Forwarded-For` hop only with `CLOUD_TRUST_FORWARDED=1` / `CLOUD_TRUST_PROXY=1`
  (`server/web.rs:433`). An IPv4 address is its own bucket, an IPv6 address shares one with its
  `/64` (`server/web.rs:419` `bucket_addr`), and the bucket map holds at most 50 000 entries, least
  recently used evicted first (`:843-925`; review M7 server half, fixed 2026-10-13). Tests: `api`
  `rate_limit_writes_per_token_per_address_and_forwarded`, `rate_limit_pair_poll_and_relay_ticket`;
  `production` `rate_limiter_trips_on_magic_links_and_pairing_codes`; `web::tests`
  `ipv6_keys_by_slash_64_and_ipv4_by_address`, `bucket_map_is_capped_least_recently_used_first`.
- Magic links also per email address: 5 mails per 15 minutes per normalised address (lowercased,
  `+tag` dropped, keyed by its SHA-256) on top of the per-address bucket (`CLOUD_MAGIC_LINK_PER_EMAIL`,
  `0` off) — `server/routes/account.rs:186-197,211-227`, `server/web.rs:753-759,866`. An extra request
  gets the same `202` and no mail, so the answer says nothing about the address; counted as
  `orrery_cloud_limited_total{reason="dropped",limit="magic-link-email"}`. Test: `production`
  `magic_links_limited_per_email_without_enumeration`.
- Logout and revoke set `revoked_at`, scoped to the caller's account — `server/routes/account.rs:461`,
  `:503-540`. A browser's logout also revokes the account's live relay tickets and the `Web chat · …`
  client tokens older web apps minted (`:476`). Test: `api` `logout_revokes_the_web_apps_relay_tokens`.
- The web chat holds no account-wide token (review M2, fixed 2026-10-13): each attach presents a
  relay ticket (`POST /relay/ticket`, one machine and session, 60 s, no API route), held in memory
  only and asked for again 10 s before it ends (`cloud/web/src/app/state/relay-token.ts:35`). The
  client token older versions kept in `localStorage` is dropped and revoked as itself at start and
  on sign-out (`relay-token.ts:72` `migrate`, `cloud/web/src/app/api/cloud-api.ts:140`
  `revokeHeldToken`, `cloud/web/src/app/state/cloud.store.ts:166`). Tests: vitest
  `relay-token.spec.ts`, `cloud-api.spec.ts`; e2e `new-session.spec.ts`.
- Client tokens expire **30 days after their last use** (sliding: every accepted call and every relay
  verification moves `expires_at`; relay tickets keep their 60 s and never slide) —
  `server/auth.rs:36,94,116-160`. Web sessions are a fixed 30 days (`server/auth.rs:22`). An expired
  token is `401 token_expired` with how to sign in again (`server/auth.rs:174,223`), not a generic
  refusal: `orrery` says "token expired … `orrery login`" (`orrery-cli/src/cmd/cloud.rs`, `person_call`),
  the desktop app "sign in again from Settings → Cloud" (`ade/src-tauri/src/cloud/mod.rs`, `failure`), and the
  web app signs out, stops polling and lands on `/sign-in?expired=1` with a line saying why
  (`cloud/web/src/app/state/cloud.store.ts`, `signedOutBy`); its relay ticket is asked for again when the
  relay refuses it (`cloud/web/src/app/state/session-streams.ts`, `explainRelayError`). No migration: the
  `expires_at` column existed; untimed client tokens get a deadline on their next use.
- A client token cannot revoke a web session (`403`, "do it from the web app") —
  `server/routes/account.rs:448-470`: a stolen device token cannot lock the person out of the page
  where they would revoke it.
- The relay caches a verification 60 s (`VERIFY_TTL`), refusals too, and never past the token's own
  `expires_at` from `/relay/verify` (`relay/server.rs:558` `cache_for`, `:806` `verify`; review L4
  relay half, fixed 2026-10-13). The cache holds 10 000 answers, the least recently used evicted
  first (`:108`, `:322` `Lru`; review I4, fixed 2026-10-13): a new socket's check sees a revocation
  within a minute.
- Open relay sockets are re-checked and closed on revocation (review M1, fixed 2026-10-13). Every
  `RELAY_REVERIFY_SECS` (300 s) the relay asks `/relay/verify` again about each open node and client
  socket's token (`relay/server.rs:743` `register`, `:821` `recheck`) and closes it with `4401`
  `token_revoked: …` (`:128` `CLOSE_REVOKED`, `:430`) on a refusal, another account or (a node)
  another machine; a cloud it cannot reach closes nothing. For at once, `POST /revoke
  {token_hash | machine_id | account_id}` (`RELAY_TOKEN`, constant-time; `:1837`, `:703`
  `Relay::revoke`) closes the matching sockets (a machine: its node and the clients on it) and drops
  their cached answers. A relay ticket is not re-checked (single use, spent at verify); `/revoke` by
  machine or account covers it. Tests: `relay` `relay_reverify_closes_a_revoked_socket`,
  `relay_revoke_closes_matching_sockets_at_once`, `relay_cache_ends_with_the_token`;
  `server::tests` `a_cached_answer_ends_with_its_token`, `lru_evicts_the_least_recently_used_not_everything`.
  Cloud half fixed 2026-10-13: every revocation calls `/revoke` right after its database change
  (`server/integrations.rs:450` `revoke_on_relay`, `:534` `HttpRelayHint::revoke`) —
  `revoke_token` with the token's `tokens.hash` (`server/routes/account.rs:782`), sign-out with the
  caller's hash and, from a browser, its web-chat and ticket hashes (`:604`), machine removal and
  instance destroy with `machine_id` (`server/routes/machines.rs:301`,
  `server/routes/instances.rs:877`), account closure with `account_id` (`account.rs:985`). Best
  effort: no relay configured is a no-op, a failure or a call over 5 s is logged and the request
  still succeeds; the re-check above closes what a missed call leaves (≤ 5 min). Tests: `api`
  `relay_revoke_on_token_revoke_and_logout`, `relay_revoke_on_machine_remove_and_instance_destroy`,
  `relay_revoke_on_account_close`, `relay_revoke_wire_and_failure_is_swallowed`.
- Relay tickets are single use (review L4, server half, fixed 2026-10-13): `/relay/verify` spends a
  ticket as it admits it (label `ticket:` → `ticket-used:`, `server/routes/relay.rs:90`), a spent
  one is refused, and the answer carries the token's `expires_at`. Relay half fixed 2026-10-13: the
  relay caches the answer no longer than `expires_at`, and once a ticket opened its socket the relay
  refuses it from its cache too (`relay/server.rs:839` `spend`, `:1708`). Tests: `api`
  `logout_revokes_the_web_apps_relay_tokens`; `relay` `a_relay_ticket_opens_its_session_only`.
- The desktop app's webview never holds the client token (review L5, fixed 2026-10-13):
  `cloud_relay_ticket` mints a relay ticket in Rust for each socket and hands only that over
  (`ade/src-tauri/src/cloud/mod.rs:456`). Test: `cloud::tests::a_ticket_answer_yields_only_the_ticket`.
- Token files on devices are owner-only — `harness/core/crates/orrery-config/src/cloud.rs:219-232`.

**Open.** The relay also accepts `web`-scope tokens
(`relay/server.rs:604`); browsers may send `?token=` (dropped from Caddy's log, but a proxy
elsewhere may keep it); `write_private` writes then chmods (a short window with default mode).

### 2.3 CSRF and cookies

**Threat.** A page on another origin makes the browser write to the API with the user's cookie.

**Mitigations.** Signed double submit: `orrery_csrf` = HMAC(session) under a key derived from the
master key — `server/web.rs:6-14,261-270`; the cookie is `SameSite=Strict` and readable by the page
(`:267-274`); checked in constant time on every unsafe method without a bearer header (`:395-419`).
CORS is an exact-match allow-list with credentials — `server/web.rs:343-377,457-470`. Security
headers (nosniff, frame DENY, HSTS, `no-store` on `/api`) — `server/web.rs:138-163`.

CSRF is skipped only for a parsed `Bearer` token (`server/web.rs:543`), and any other
`Authorization` scheme is refused rather than falling back to the cookie (`server/auth.rs:246`)
(review L1, fixed 2026-10-13). Test: `api` `other_authorization_schemes_skip_neither_csrf_nor_cookie`.
`/metrics` trusts loopback only when no proxy is configured: with `CLOUD_TRUST_PROXY` set, only
`CLOUD_METRICS_TOKEN` opens it (review I7, fixed 2026-10-13; `server/web.rs:147`). Test: `api`
`server_metrics_behind_a_proxy_need_the_token`.

The web app sends `X-CSRF-Token` from the `orrery_csrf` cookie on every write and retries once
through `GET /csrf` on `403 csrf` — `cloud/web/src/app/api/cloud-api.ts:273` (release-readiness §3).

Request bodies are capped before any handler reads them: 1 MiB on any `/api` route
(`CLOUD_MAX_BODY`), 4 MiB on config uploads (`CLOUD_MAX_CONFIG_BODY`), 8 MiB on logs ingest
(`CLOUD_MAX_LOGS_BODY`), 32 MiB on a node's session push (`CLOUD_MAX_SESSION_BODY`: a turn holds
its attachments inline, node tokens only); by `Content-Length` when declared, else by reading at most the limit
(chunked); over it, `413 too_large` naming the setting — `server/web.rs:650-712` (`body_limit`,
`limit_body`), axum's own 2 MiB cut off at `:84`, `WebLimits` at `:733-803`. Test: `api`
`body_limit_413_names_the_setting_and_routes_have_their_own`.

**Open.** Limits are per process (one server is the deployment, decision 36).

### 2.4 Relay abuse

**Threat.** The relay is the one public socket every node holds open: an attacker floods it, holds
sockets, drives cloud lookups with junk tokens, or reaches another account's machine.

**Mitigations.**
- Account scoping: a client reaches only nodes of its own account — `relay/server.rs:603-607`
  (scope), `:616-623` (account match).
- The `Hello`'s token is stripped before forwarding; the node admits relayed clients on the relay's
  word and never sees a cloud credential — `relay/server.rs:632-635`, `transport/listener/channel.rs:35-44,122-129`.
- A slow client is dropped after 4096 queued messages rather than slowing the node; the node-bound
  channel is bounded too (8192, `NODE_BACKLOG`): a client whose message finds it full is closed
  (`1013`) — `relay/server.rs:89,851`.
- Limits, each configurable (`orrery-relay --help`, `[limits]` in `relay.toml`, `cloud/deploy/relay/README.md`)
  and shown by `GET /info` (`relay/server.rs:101-150,695`); breaking one closes the socket with a code
  and a reason naming the setting:
  message size 16 MiB (`1009`; the WebSocket layer cuts at twice that) — `:222,757,912,1105,1262`;
  100 messages/s per client, 2000 per node, bursts ×2 (`4429`) — `:158,916,1266`;
  32 clients per (machine, session) and 64 sessions per node socket (refused at attach) — `:517,1218`;
  64 sockets per address (`429` before the upgrade; the last `X-Forwarded-For` hop behind Caddy,
  `RELAY_TRUST_FORWARDED=1` in both compose files) — `:481-515`;
  `Hello`/challenge answer within 10 s and 90 s idle with pings every 25 s (`4408`) —
  `:807,895,1122,1282`. Tests: `orrery-relay` `tests/relay.rs` `relay_limits_*`.
- Refused verifications are cached 60 s like accepted ones (a junk token is one cloud call a minute),
  keyed by the token's SHA-256, at most 10 000 entries, least recently used evicted first —
  `relay/server.rs:108,322,806-835`.
- Per-address keys (review M7, relay half, fixed 2026-10-13): an IPv4 address (and IPv4-mapped IPv6)
  by itself, an IPv6 address by its `/64` (`relay/server.rs:309` `bucket_ip`, applied in `:902`
  `admit` to the peer or the trusted `X-Forwarded-For` hop), for both sockets per address and new
  sockets a minute; the new-socket buckets hold at most 50 000 addresses, least recently used
  evicted first (`:112` `MAX_ADDRS`, `:879` `connect_rate`), replacing the prune-full-buckets-only
  sweep. The open-socket counts drop an address at zero. Tests: `relay`
  `relay_limits_count_an_ipv6_prefix_as_one_address`; `server::tests`
  `ipv6_counts_by_its_64_and_mapped_ipv4_as_ipv4`.
- An open socket's token is re-checked every 300 s (`RELAY_REVERIFY_SECS`) and the socket closed with
  `4401 token_revoked` when refused; `POST /revoke` closes at once (§2.2, review M1).
- New sockets per address: 120 a minute (`connects_per_minute`, `RELAY_MAX_CONNECTS_PER_MINUTE`),
  bursts of the same, counted before the upgrade and before any token check, so refused and failed
  attempts count too; over it, `429` with `Retry-After` naming the setting —
  `relay/server.rs:505-568` (`connect_rate`, `admit`), `:766-785` (`Refusal`); listed by `/info`
  (`:155`). Test: `relay_limits_connects_per_minute`.
- `/hint` and `/revoke` require `RELAY_TOKEN`, compared in constant time (SHA-256 of both,
  XOR-folded) — `relay/server.rs:256,1837`; Orrery Cloud's Caddy refuses `/relay/hint` from outside (`cloud/Caddyfile`).
- Deployment: only 443 open, distroless nonroot image, read-only root, no capabilities
  (`cloud/deploy/relay/compose.yml`); the systemd unit runs as a dynamic user with a syscall filter
  (`cloud/deploy/relay/orrery-relay.service`).
- The relay stores nothing: no configuration, keys or files (decision 0007 §3).

**Open.** Limits are per relay process
(two relays, twice the sockets); the relay is trusted with plaintext (no end-to-end encryption,
decision 0008 §3).

### 2.5 Instance egress and inbound

**Threat.** A session's code (or a prompt-injected agent) attacks the instance, other sessions, the
control plane, or uses the instance to attack others.

**Mitigations.**
- Nothing reaches an instance: a per-instance provider firewall with no inbound rule (port 22 only
  with owner keys) plus `ufw default deny incoming` — `server/provider.rs:106-114,149-157,615-619`;
  sshd keys-only (`:578`). The node dials out (decision 0008 §2).
- The join token travels in a root-only 0600 file, never on a command line, and is shredded after
  join — `server/provider.rs:592-596,624`; stored hashed, one use, cleared on join, failure and destroy —
  `server/routes/instances.rs:274-282,662,678,440,798`. `install.sh` with `ORRERY_JOIN_ENV` also
  shreds it, and keeps it only when the join failed.
- One container per session on its own bridge network, no Docker socket (a mount naming it is
  refused, `runner/runner.rs:611`) — `runner/runner.rs:5-11`; memory (no swap), CPU and PID
  limits, optional disk quota (`:1293-1301`); published ports on 127.0.0.1 (`:634`); caches
  read-only by default (`:606`).
- The socket guard is by place, not only by name (review L6, fixed 2026-10-13): a mount source
  is refused when it, or what it resolves to, is the socket or any directory holding it (`/`,
  `/run`, `/var/run`, `DOCKER_HOST`'s path, a directory with a `docker.sock`) —
  `runner/runner.rs:632`, `:1407` `exposes_docker_socket`. Test:
  `runner::tests::a_parent_of_the_docker_socket_is_refused_too`.
- `POST /sessions` refuses a `repo` starting with `-` and a `branch` that `git check-ref-format
  --branch` would refuse or that starts with `-`, so neither reaches `git` as an option (review L3,
  server half, fixed 2026-10-13; `server/routes/commands.rs:83`, `:96`). Test:
  `routes::commands::tests::repo_and_branch_are_never_git_options`. Node half (review L3, fixed
  2026-10-13): `prepare_as` checks both before git runs (`cli/node_sessions.rs` `check_repo`,
  `check_branch`) — `repo` is an `https://`/`ssh://` URL, `git@host:path` or an absolute path, never
  a leading `-`, a control character, `<transport>::`, `file://`, `http://` or `git://`; `branch`
  follows `check-ref-format --branch` — and every git call puts `--` before its positionals.
  Local paths are not confined to the workspace root: a personal node is asked for the person's
  own repositories wherever they are. Test:
  `node_sessions::tests::repo_and_branch_from_the_cloud_are_checked_before_git_sees_them`.
- The retention sweep reads a session's git state as root with `-c safe.directory=<that
  workspace>` (exact path, never `*`), `core.fsmonitor=false` and `core.hooksPath=/dev/null`
  (`cli/node_limits.rs` `host_git`), and a state git cannot read counts as unpushed work, so the
  session is kept and flagged, never removed (review L9, fixed 2026-10-13). Test:
  `node_limits::tests::unpushed_reads_another_owners_workspace_and_unknown_counts_as_work`.
- Hardened (2026-10-13, `runner/runner.rs:1268-1318`, README "Hardening"): uid 1000 whatever the
  image says (`:660`), `CapDrop ALL` with nothing added (`:1302`), `no-new-privileges` (`:1304`,
  so the image's passwordless `sudo` no longer works), Docker's default seccomp, not privileged
  (`:1305`), the OOM killer on, `nofile` 65536 (`:1307`), `/tmp` a size-capped tmpfs (`:1308`,
  `:1340`), hostname = the session id (`:661`), no extra hosts, `--init`. Every toolchain of the
  universal image builds with no capability. Sidecars get decision 0009's 512 MiB / 0.5 CPU /
  256 PIDs and `no-new-privileges` (`:1375-1393`).
- Session bridges cannot reach the instance (2026-10-13): the runner names each bridge's interface
  `orr-<11 hex>` (`runner/runner.rs:344`, `:540`); cloud-init writes `/etc/orrery/docker-user.sh`
  and `orrery-docker-user.service`, enabled right after Docker (`server/provider.rs:497-541,
  607-622`). Forwarded from `orr+` (`DOCKER-USER` → `ORRERY-FWD`): `169.254.0.0/16`, the metadata
  service that serves the user data, is dropped (`:509`), and so is another session's bridge.
  To the host itself (`INPUT` → `ORRERY-IN`, rule 1, ahead of ufw): every address of the
  instance — public, private, every Docker gateway — is dropped (`:515`), so an open port 22
  is not open to a session; replies to what the host opened (the node's published port) pass.
  No LOG rule. Verified on Ubuntu 24.04 + Docker 29.1.3 under cloud-init
  (`docs/stack-walkthrough.md` "Session bridges walled off"). The same two chains are written in
  `ip6tables` (review I5, fixed 2026-10-13): `ORRERY-FWD` drops `fe80::/10` and `-o orr+`, jumped
  from `DOCKER-USER` and `FORWARD`; `ORRERY-IN` from `INPUT` — so turning on Docker IPv6 opens
  nothing. Test: `production::cloud_init_runs_the_node_agents_contract`.
- Account closure cannot race instance creation (review M5, fixed 2026-10-13): migration
  `0006_account_closing` adds `accounts.closing_at`; `db::mark_closing` sets it atomically with the
  "no instance still being created" check, `POST /instances` refuses a closing account with
  `409 account_closing` in the insert's own transaction, and the provisioner checks before the
  firewall, before the server and after it (a gone row or a closing account → the server is
  deleted, the instance failed, billing stopped). Test:
  `api::instance_creation_refused_while_the_account_is_closing`.
- Users are isolated by instance: two accounts never share a VPS (decision 0005 §5).

**Open.** Egress is unrestricted by design for now (decision 0008 §2) except the instance and its
metadata address; the instance's private network (another of the owner's instances, RFC1918) is
still reachable; the root filesystem stays writable (`mise` installs into it); the disk quota is dropped
on drivers that refuse it (`runner/runner.rs:686-698`); sidecars keep Docker's default
capabilities less five.

### 2.6 Vault keys

**Threat.** A database or backup leak exposes provider keys; a lost master key loses every secret.

**Mitigations.** Each account has a data key wrapped with AES-GCM under an HKDF key from the master
key (salt: account id) — `server/crypto.rs:1-6,93-119`; values are bound to account/layer/key as
associated data (`:121-140`). The master key comes from the environment and is required outside
`CLOUD_DEV` — `server/config.rs:61,73-84,210-216`. Rotation re-wraps every data key in one
transaction, all or nothing — `server/rotate.rs:18-45`, `orrery-cloud rotate-key` (`server/main.rs:75-95`).
Secrets go only to node tokens of the account, audited (2.1). On the node they land in its own
`~/.orrery/config.toml` (0600, `config/cloud.rs`). A container session never gets that file
(security review H2, fixed 2026-10-13): each time its `serve` starts the node renders a
configuration for it alone — `render_session_config`, `cli/node_sessions.rs:1983` — with the
provider in use (`[provider]`, or `[providers] default` and the `--provider` the node runs with),
`[permissions]`, `[budget]`, agents and extensions, and without `[cloud]`, `[node]` or any other
provider's table. Each key it keeps rides into the `serve` process as an environment variable
(`docker exec` env, not the container's config, not an image layer), the file saying only
`apiKey = "$ORRERY_KEY_…"` (decision 0003's secret rule; `externalise_keys`, `:2054`); the file
itself is written 0600 to the container user's `~/.orrery/config.toml` by `serve`'s shell line
(`serve_line`, `:1896`; rendered at `:1337`), after the setup's cache commit, and holds no
secret. Nothing is mounted any more; an older node's `session-config/` copy is removed at start
(`:675`).

**Open.** No KMS/HSM: the key sits in `cloud/.env`; a host compromise is a vault compromise. A
backup is only as safe as the master key kept apart from it. Code running in a session can read
the key of the provider that session uses (its own process environment): a node-side provider
proxy would keep even that out; not built. A secret under another key name (an MCP server's
`env`) is passed as written.

### 2.7 Push payloads

**Threat.** Push services (Google, Apple, Mozilla) see notification payloads. A subscription's
endpoint is a URL the browser sends, so a forged one would make the cloud call any host (SSRF).

**Mitigations.** Payloads carry only `{kind, machine_id, session_id}` — `server/routes/push.rs:274-275`,
encrypted per RFC 8291 and signed with VAPID (`server/webpush.rs`); only the endpoint's host is logged
(`server/routes/push.rs:283-285`). No prompt, file name or model output leaves in a push.

Endpoints are allow-listed (review M4, fixed 2026-10-13): `https://` on a known push service
(`server/webpush.rs:168` `PUSH_HOSTS`: `fcm.googleapis.com`, Mozilla autopush, `*.push.apple.com`,
`*.notify.windows.com`) or a host in `CLOUD_PUSH_ENDPOINT_ALLOW` (self-hosted; a bad entry stops the
start, `server/main.rs:178`); never an IP literal or userinfo (`server/webpush.rs:252` `check`).
Checked at subscribe (`server/routes/push.rs:152`) and again before each send, where a refused row
is removed (`server/webpush.rs:412`). The push client follows no redirect, uses no proxy, and
resolves through `PublicOnly` (`:341`), which drops private, loopback, link-local, CGNAT, ULA and
other non-public addresses and refuses a name left with none (`:294` `is_public`, `:362`
`push_client`). Tests: `webpush::tests` (4), `api` `push_endpoints_must_be_known_push_services`.

**Open.** A subscription goes to whichever account registered it last (`server/routes/push.rs:161-166`);
`session_id` is not length-checked.

### 2.8 Supply chain: install and release

**Threat.** A tampered binary reaches every machine through `curl | sh`.

**Mitigations.**
- The install scripts verify the archive's sha256 against `harness-latest.json` before writing
  anything, and refuse a pinned version the manifest does not match — `landing/install.sh`,
  `landing/install.ps1`; tested against a fake release (`harness/install/test/`).
- Releases are built only by CI from a tag (`.github/workflows/harness-release.yml`) with a pinned
  toolchain, `--locked`, and `SHA256SUMS` published beside the archives; the relay image carries
  SBOM and provenance attestations (`.github/workflows/relay.yml`).
- The manifest and the archives are served over HTTPS from GitHub; the script itself from the
  landing site over HTTPS.
- HTTPS only (review L7, fixed 2026-10-13): `install.sh` refuses an `ORRERY_MANIFEST_URL` or an
  archive `url` that is not `https://` (plain http only to 127.0.0.1/localhost, for local mirrors and
  the release test) — `landing/install.sh:73` `need_https`; curl runs `--proto '=https'
  --proto-redir '=https'`, wget `--https-only` where it has it (`:80` `fetch`); `install.ps1:30`
  `Need-Https` does the same.
- The universal image checks `mise` against its release's sha256 before running it (review L8, fixed
  2026-10-13; `cloud/image/Dockerfile:41` `MISE_SHA256`, bumped with `MISE_VERSION`).

**Open.** No signature beyond TLS + checksum (the manifest and the archive come from the same
place: whoever can write a release can write both). Next: sign `SHA256SUMS` (minisign, as the desktop app
updater does, or Sigstore) and verify in the scripts. macOS binaries are unsigned and not notarised.

### 2.9 Local machine

Loopback clients need no token — `transport/auth.rs:92` (`admit`): the TUI, `orrery attach`
and the desktop app's Rust side (`ade/src-tauri/src/harness/mod.rs`, reqwest to `http://127.0.0.1`).
A browser page is not one of them (security review H1, fixed 2026-10-13): `Peer::classify`,
`transport/auth.rs:127`, called by `listener/ws.rs:153` before the upgrade and by
`listener/http.rs:288-294` on every route, refuses with `403` any request whose `Origin` is not on
`[node] allowed_origins` (default none, `config/node.rs:64`), and counts as remote (token
required) any request with an `Origin`, a `Sec-Fetch-Site`, or a `Host` that is not loopback or
the bound address (`:166`, DNS rebinding). `node.stop` follows the same test
(`listener/http.rs:482`). Any other local user, or a local proxy that strips those headers, still
reaches the node: acceptable on a single-user PC; on a shared host, run the node under its own
user.

The desktop app's `harness_file_diff` refuses a path any part of which is a symlink or junction (review I6,
fixed 2026-10-13; `ade/src-tauri/src/harness/mod.rs:560` `no_symlink_in`). Test:
`harness::tests::a_file_diff_refuses_symlinks`.

The host-side change watcher (security review M6, fixed 2026-10-13) reads the session's `/work`
as the node's user without following anything the session made: `lstat` only
(`runner/watch.rs:498`), a symlink reported by its target text (`symlink: true`), anything not a
regular file skipped, files opened `O_NOFOLLOW | O_NONBLOCK` and checked to be the file `lstat`
saw (`read_disk`, `:580-602`), at most 1 MiB read per file or indexed blob (`MAX_READ`, `:57`;
larger is reported by size), and at most 10 000 tracked / 50 000 pending paths per session
(`:60-63`, `ChangeSet::apply` `:141`). Logs: the cloud logs route templates only, never headers,
bodies or queries (`server/web.rs:16-20,127`); SMTP credentials are never logged (`server/mail.rs:43-51`).

### 2.10 Account closure (data deletion)

**Threat.** A closed account that leaves a running server, a live subscription or a working token
behind; or a stolen device token that closes the account.

**Mitigations.**
- `DELETE /api/v1/account` takes a browser session only (`WebUser`: a paired device's client token
  is refused with 403) and, from a cookie, the `X-CSRF-Token` (§2.3); the body must repeat the
  account's email — `server/routes/account.rs` (`close`).
- Subscriptions are cancelled and servers deleted before any row goes; a refusal is logged and
  answered per item, never silently dropped (`server/provider.rs` `destroy_all_for_account`).
  Refused while a server is still being created, so no server is created after its account is gone.
- Every token is revoked, then the account row is deleted; every table hangs off it with
  `ON DELETE CASCADE` (machines, sessions, logs, config, vault key, SSH keys, push subscriptions,
  billing lines). One `audit` line with ids and counts, never the email.
- Left: backups keep the rows for 14 days (`cloud/README.md` "Backups"); invoices stay with Stripe.

## 3 · Open items, by priority

| # | Item | Where |
|---|---|---|
| 1 | Sign release checksums; verify in install.sh/ps1 | release, landing |
| 2 | ~~Container hardening: `cap_drop`, `no-new-privileges`, non-root user, sidecar limits, metadata IP and host blocked from session bridges~~ (done 2026-10-13, §2.5) | instance provisioning |
| 3 | KMS for the master key | operations |
| 4 | Egress policy per session (decision 0008 open question) | platform |
| 5 | End-to-end encryption node ↔ client (decision 0008: "not for now") | platform |

Closed 2026-10-13: the web chat's account-wide token (§2.2, relay tickets), sign-in bound to the
browser that started it (§2.2), push endpoints allow-listed (§2.7), per-address buckets by IPv6 `/64`
with a capped map (§2.2, §2.4, cloud and relay), open relay sockets re-checked and closed on
revocation (§2.2, relay half; the cloud's `/revoke` calls still to add), relay limits (§2.4), client token TTL + clean "sign in again" in every client
(§2.2), client tokens may not revoke web sessions (§2.2), the web app's `X-CSRF-Token` (§2.3),
the server's request body limit (§2.3), server rate limits beyond sign-in and pairing (§2.2), the
relay's new-connection rate per address (§2.4), magic links per email address (§2.2), account
closure with data deletion (§2.10), the node sign-in nonce and one node token per machine (§2.1),
container hardening in the runner (§2.5: no capabilities, `no-new-privileges`, uid 1000, sidecar
limits, `/tmp` tmpfs, `nofile`), session bridges walled off from the instance and its metadata
address (§2.5, cloud-init `docker-user.sh`).
Node tokens stay untimed by decision (§2.1, release-readiness "Decisions taken without asking").
