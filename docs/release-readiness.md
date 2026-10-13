# Release readiness

The checklist the platform is measured against before it is called usable in production, and the
log of decisions taken during the build without asking (so they can be reviewed in one place).
Updated as the build advances; a box is ticked only when the thing is verified, not when it is written.

Status legend: ✅ verified · 🟡 built, not verified end-to-end · ❌ missing · ⏭ deliberately out of the first release

## 1 · Harness node (plans 01, 07)

| Check | State | Evidence |
|---|---|---|
| `orrery node up/down/status`, survives logout, restarts on boot (Windows task, systemd, launchd) | 🟡 | plan 01 agent; tests `orrery-cli` node |
| Many sessions per node; `Hello.session`; `sessions.list`; `sessions.new {repo}` / `sessions.end`; heartbeat with real state + extension inventory | 🟡 | tests `node`, `node_sessions`, `cloud` (heartbeat shape, queued `start_session`) |
| Token auth; loopback without token for the local TUI; refusal message tells how to get a token | 🟡 | |
| Pipe clients answer consent; late-join snapshot to the joiner only; store fallback | 🟡 | |
| `orrery attach [machine/]session` interactive, same renderer as bare `orrery` | ✅ | through the relay in two ConPTYs (`relay.py`), `harness/docs/running-locally.md` §12; a relayed attach ends when the node goes (no auto re-attach) |
| `run -p` / `--json` unchanged | 🟡 | targeted tests |
| Node joins a relay and reconnects with backoff | ✅ | `orrery node join` (device code / `--env-file`, which now also starts the node), signed challenge; `orrery-relay` tests/relay.rs, `orrery-cli` tests/cloud.rs; by hand: node killed → offline → restarted → online (`relay.py`) |
| Node fetches its config (providers, extensions, agents, permissions) from the control plane | 🟡 | `/node/config` merged into `~/.orrery/config.toml` (hand keys kept, 0600); at join, every 5 min, on relay hint (`hint {what: "config"}` → fetched at once: tests/cloud.rs); new sessions use it, running ones keep theirs |
| Session runner: container per session from `orrery-universal`, limits, workspace mount | 🟡 | wired into `orrery node` (`[node] sessions = "container"`, harness decision 0046): setup, self-heal brief, `serve` inside bridged, hibernate/resume, end; `orrery-cli --test node_container` passes on Docker 29 with a glibc stand-in and a Linux build; not run on an instance or with the real universal image |
| Environment detection → manifest; `.orrery/environment.toml`; cache layer | 🟡 | `orrery-runner` detect/manifest tests; cache commit + reuse in the Docker test; not run against the real universal image |
| Live file changes streamed to clients | 🟡 | on the wire for host and container sessions (`orrery.session.changes`, typed, both stores, fixture `ui-changes.jsonl`, never on json; tests `node_sessions`, `node_container`); drawn by every client: ratatui and Ink (`orrery_cells::session` / `@orrery/cells` `session`; tests `ratatui --test session_changes`, `ink test/session.test.tsx`), `orrery-session-rail` for the web app and the ADE (`chat-angular test/rail.spec.ts`), the ADE deck badge (`deck.spec.ts`); `ui-changes.jsonl` (pushed, empty) passes in `orrery-client`, sdk-ts, Ink, ratatui and the chat. Not seen against a real container session in a terminal or a browser |
| Permissions `commit` / `push` honoured by the git tools (consent per key) | ✅ | `orrery-ext-git` `commit`/`push`/`pr`; allow/ask/deny with the command and the key; unnamed → ask; `run -p --json` (tests/git_permissions.rs) and the TUI (`git_consent.py`, ConPTY) |
| Install: `curl -fsSL https://orrery.kouji.dev/install.sh \| sh`, `irm …/install.ps1 \| iex`; sha256 checked before writing; `ORRERY_VERSION` pin; `ORRERY_JOIN_ENV` / `ORRERY_RELAY` join and start the node | 🟡 | `landing/install.sh` (sh -n, shellcheck clean), `landing/install.ps1` (parser clean); `harness/install/test/fake-release.sh` + `.ps1` against a local fake release: Linux (static musl build from the relay Dockerfile's `bin` target, dash in `node:22-bookworm-slim`) and Windows (host build, Git Bash + PowerShell 7): clean install, reinstall over a present binary, pin mismatch refused, missing target refused, tampered archive refused with nothing written; `ORRERY_JOIN_ENV` with HOME unset as root against an unreachable cloud fails and keeps the join file. Not run on macOS; join against a real cloud not run |
| Release: `harness-v*` builds `orrery` + `orrery-relay` for linux x86_64/aarch64 (static musl), windows x86_64, macOS aarch64; `SHA256SUMS`, `harness-latest.json` in `kouji-dev/orrery-releases`; `pnpm release:harness` | 🟡 | `.github/workflows/harness-release.yml` (actionlint clean), `scripts/release/bump-harness.mjs` (`node --test`, `--dry-run`), `harness/install/make-manifest.mjs` (`node --test`); host `cargo build --release -p orrery-cli -p orrery-relay` ok; `cargo zigbuild --target x86_64-unknown-linux-musl --features orrery-cli/providers` ok in Docker (static, stripped, 48 MB `orrery`); aarch64-musl and macOS not built locally; the workflow has not run in CI |

## 2 · Relay (plan 02)

| Check | State | Evidence |
|---|---|---|
| WebSocket listener in `orrery-transport`, one frame per message | 🟡 | `listener/ws.rs` (`/ws` on the node's HTTP port), reply frame on ws + pipe; `orrery-transport` tests/ws.rs |
| `orrery-relay` binary: routes client ↔ (machine, session); presence to the control plane | 🟡 | `orrery-relay` tests/relay.rs (mock cloud); real `attach machine/session -p` through it in `orrery-cli` tests/cloud.rs |
| TLS (behind a reverse proxy or built in); RELAY_TOKEN to the control plane | 🟡 | built-in TLS (`RELAY_TLS_CERT/KEY`) built, untested; RELAY_TOKEN on `/relay/*` exercised against a mock |
| Two clients on one session through the relay see each other's turns; consent first-answer-wins | ✅ | in-process: `relay_two_clients_one_turn_consent_from_the_other`; two real terminals through the relay (`relay.py`, 2026-10-13) |
| Self-host packaging: relay image, service unit, TLS on 443 only | 🟡 | `cloud/deploy/relay/` (distroless static image, compose with Caddy TLS-ALPN, hardened `orrery-relay.service`, runbook); `.github/workflows/relay.yml` pushes `ghcr.io/kouji-dev/orrery-relay` on `harness-v*` (actionlint clean); Caddyfile `caddy validate`, `docker compose config` ok; image built locally (17.5 MB), run read-only with no capabilities: `/health`, `/info`, `/hint` with a wrong token → 401; not deployed behind a real certificate |

## 3 · Orrery Cloud server (plan 03)

| Check | State | Evidence |
|---|---|---|
| Sign-in: GitHub OAuth, magic link; sessions, tokens | 🟡 | `cloud/server` tests (mock providers) |
| Device-code pairing; node identities | 🟡 | |
| Machines registry, presence, session summaries | 🟡 | |
| Config + vault, delivered only to node tokens, audited | 🟡 | |
| Instances: sizes, create → ready, power, destroy (Hetzner behind a trait) | 🟡 | mock provider only |
| Billing: line items, total, next invoice | 🟡 | Stripe mock only |
| Real SMTP sender for magic links | 🟡 | `mail.rs` (lettre, rustls); `tests/production.rs` `smtp_mailer_sends_the_magic_link` on a recording transport; no real SMTP server tried |
| Real Hetzner calls tested against the API (one manual run with a token) | 🟡 | request shapes (server create with `user_data` + firewalls + labels, status, shutdown/poweron/reboot, delete, firewall create/set_rules/delete) checked against wiremock fixtures (`hetzner_request_shapes`); the manual run with a token is still to do |
| Real Stripe (customer, subscription per instance, webhook) | 🟡 | `stripe.rs`; `stripe_flow_card_subscription_cancel_and_webhook` against wiremock (card required → Checkout → signed `payment_method.attached` → subscription with idempotency key → cancel on destroy → `invoice.payment_failed`); not run in Stripe test mode |
| Real Web Push (VAPID, payload encryption) | 🟡 | `webpush.rs` (RFC 8291 + 8292, no OpenSSL); `web_push_encrypts_the_payload_and_signs_vapid` decrypts as a browser and verifies the ES256 JWT; not received on a real phone |
| Postgres for the hosted deployment; migrations run on deploy | ⏭ | SQLite (WAL) for the first release; migrations run at start. Path written in `cloud/README.md` (Postgres): feasible without workspace pin changes via `tokio-postgres` |
| Deploy: container image, env, TLS, backups, health endpoint | 🟡 | `cloud/Dockerfile` built locally and smoke-run (`healthcheck`, web app deep link, API 404 JSON, magic link, `orrery-relay --version`); compose config validated; Caddy TLS, the backup loop and the CI push not run yet |
| Rate limiting, CSRF on cookie routes, secure cookie flags, CORS for the web app | 🟡 | `web.rs`; tests `csrf_guards_cookie_writes_and_not_bearer_ones`, `rate_limiter_trips_on_magic_links_and_pairing_codes`, `cors_allow_list_and_preflight`; the web app sends `X-CSRF-Token` from the `orrery_csrf` cookie on every write (retries once through `GET /csrf` on `403 csrf`): checked against the real server in `cloud/web` dev:stack and `e2e/real-stack.spec.ts` |
| Web app gaps: start/stop a session, restart, extensions + versions, machine metadata, session fields, card on file, SSH keys, relay address, batch config save, `notify.*`, static serving | 🟡 | routes in `cloud/README.md` (API additions); `tests/production.rs`. Web app uses all of them (`cloud/web`, mocked e2e `settings.spec.ts`, `new-session.spec.ts`); start + attach verified against the real server, relay and node (`e2e/real-stack.spec.ts`); stop and restart not run against a real node (the node refuses `restart`: "not something this node does yet"); card on file only against the mock billing; static serving not tried with `CLOUD_WEB_DIST` |
| Request ids, one log line per request (route template only), JSON errors everywhere, `/healthz` + `/readyz`, SIGTERM drain | 🟡 | `health_ready_request_ids_and_json_errors`; logs audited for secrets (push endpoints and SMTP credentials never logged) |
| Vault master key rotation | 🟡 | `orrery-cloud rotate-key`; `rotate_key_rewraps_every_data_key` |

## 4 · Orrery Cloud web app + phone (plans 03, 06)

| Check | State | Evidence |
|---|---|---|
| Every screen of `CloudApp-00-Prototype` built on kouji-ui, graphite + paper | 🟡 | agent B; settings now add card on file, display currency, quiet-hours window, SSH keys, this browser's push and install; machine detail adds restart, SSH per instance, extensions with versions, uptime, latency, location, stop |
| Real dev loop: `pnpm -C cloud/web dev:stack` (server + relay + dev server with the Caddy-shaped proxy) | ✅ | `cloud/web/scripts/dev-stack.mjs`, steps in `cloud/web/README.md`; run by hand: magic link from the log signs in through the proxy, a cookie write without `X-CSRF-Token` is `403`, with it `200` |
| Chat mounted (`@orrery/chat`) over the relay WebSocket | ✅ | `WebSocketTransport` to `attach_url` with a browser client token (the browser pairs itself); late-join snapshot, send, consent answered from the web and settled by the node: `e2e/real-stack.spec.ts` (real `orrery-cloud`, `orrery-relay`, `orrery node`, fixture provider) |
| Phone layout + PWA manifest + service worker | 🟡 | Chrome device emulation: `e2e/phone.spec.ts`, `e2e/push.spec.ts`; install prompt wired (`beforeinstallprompt`), not seen in headless; offline shell not checked offline |
| Push subscription + "needs you" notification received on a phone | 🟡 | subscription with `GET /push/vapid` → `PushManager.subscribe` → `POST /push/subscriptions` wired; Playwright's Chromium has no push service (refused, reason shown); a push delivered over CDP shows the notification whose URL opens the consent sheet (`e2e/push.spec.ts`); not received on a phone yet |
| Sign-in and pairing pages against the real server | ✅ | magic link (cookie session) and `/pair?code=` approving a real `orrery node join`: `e2e/real-stack.spec.ts`; GitHub checked only as "off on this server" (no OAuth app in the test) |
| e2e against mocked API | ✅ | 13 specs green (`sign-in`, `new-session` ×2, `phone` ×2, `create-instance`, `extension`, `provider`, `settings` ×2, `push` ×2); mocks follow the new shapes and refuse writes without the CSRF token |

## 5 · ADE (plan 05)

| Check | State | Evidence |
|---|---|---|
| New design applied (shell, components, motion, keys, Paper theme) | 🟡 | agent C |
| Chat panel on `@orrery/chat`, attached to a local node started by the ADE | 🟡 | |
| Attach to a relayed machine from settings | 🟡 | Settings → Orrery Cloud sign-in (device code, token store `src-tauri/src/cloud`, Rust tests), machines/sessions, attach through `/client/<machine>/<session>`, New session via `sessions.new`; `e2e/relay-session.spec.ts` with the cloud and relay played in the page; not yet against the real `orrery-relay` from the running app |
| Deck (App-01), Needs you (App-04), keys (ADE-10), updates (ADE-12) | 🟡 | `e2e/deck.spec.ts`, `needs-you.spec.ts`; vitest deck/needs-you/keymap/updater; checked in the dev build, not yet in the Tauri app |
| Live changes + setup in the chat tab and the deck (file badge, setup state, "Open changes" into the worktree diff for a local session) | 🟡 | vitest `deck.spec.ts`, `harness-chat.spec.ts`; `pnpm -C ade build` clean; not checked in the running app against a container session |
| Initial bundle under the 2.5 MB budget | ✅ | `pnpm -C ade build`: 2.14 MB initial |
| Existing e2e suite still green (run at release) | ❌ | |
| Release 0.25.0 with the binary rename (`orrery-ade.exe`) after users adopt 0.24.10 | ❌ | memory: ade-binary-rename-and-merge |

## 6 · Universal image

| Check | State | Evidence |
|---|---|---|
| Dockerfile lints; CI builds and pushes `ghcr.io/kouji-dev/orrery-universal` | 🟡 | `docker build --check` ok; CI not run yet |
| Image actually built once and smoke-tested (`mise ls`, toolchains run) | ❌ | 10–15 GB build |

## 7 · Cross-cutting

| Check | State | Evidence |
|---|---|---|
| Secrets never logged; vault master key from env/KMS; key rotation documented | 🟡 | cloud server: tracing calls audited, route templates only, Caddy log drops token/cookies; `rotate-key` + runbook in `cloud/README.md`. KMS not used (env key) |
| Threat review: node token theft, relay abuse, instance egress | 🟡 | [`docs/security.md`](security.md): assets, eight threats with mitigations cited `file:line`, ten open items by priority (top: signed checksums, relay limits, token TTLs, CSRF header in the web app, container hardening); not reviewed by a second person |
| Operations runbook: deploy, rotate `RELAY_TOKEN` / `CLOUD_MASTER_KEY`, backups and restore, upgrades, monitoring, incidents | 🟡 | [`docs/operations.md`](operations.md), with `cloud/README.md` and `cloud/deploy/relay/README.md`; no restore drill run yet |
| Observability: per-session logs and metrics reach the web app; server metrics | ❌ | |
| Docs: `docs/plans/*` boxes reflect reality; decisions written for anything that moved | 🟡 | |
| Pricing and sizes confirmed; Terms, privacy, refund text | ❌ | user |
| Landing page reworked to the platform | ❌ | needs the user's discussion |

## Decisions taken without asking

Each entry: what, why, how to reverse. The user reviews this list; anything wrong becomes a fix.

1. **2026-10-12 · `cloud/server` uses rusqlite, not sqlx.** sqlx's `libsqlite3-sys` conflicts with the workspace's rusqlite pin and the root `Cargo.toml` was off-limits to the agent. Reverse: allow a root pin change and migrate; or keep rusqlite and add a Postgres path behind a trait.
2. **2026-10-12 · Instance prices are stored in EUR cents** (Hetzner bills in EUR); the mockups show USD. Reverse: a display currency per account.
3. **2026-10-12 · Power-off keeps billing** (Hetzner charges for stopped servers). Shown in the UI copy. Reverse: destroy instead, or absorb the cost.
4. **2026-10-12 · Chat UI is a shared Angular library (`@orrery/chat`)**, not an app: used by `cloud/web` and the ADE. No demo page or standalone build.
5. **2026-10-12 · WebSocket Hello carries `token`, `machine`, `client`, `draws`** (additive; servers that do not know them ignore them). To be confirmed against the relay implementation.
6. **2026-10-12 · No `deny-always` consent key**; input sent to a run that takes none is queued (matches the mockups).
7. **2026-10-13 · WIP commits land on the branch per milestone** ("wip(platform): …") because the run is autonomous; the user reviews them with `git log`.
8. **2026-10-13 · The session runner is its own crate, `orrery-runner`, pinning `bollard` 0.19 and `notify` 6.1.1 locally** (notify is the ADE's version: one copy). Not wired into `orrery node` yet; the README holds the wiring plan. Reverse: fold it into `orrery-cli` when wired.
9. **2026-10-13 · `environment.toml` merges over detection entry by entry** (toolchain by `(tool, dir)`, install by `dir`, service by `name`), with `detect = false` to make the file the whole truth. Decision 0006 §4 reads "file if present, else detected"; merging lets a file pin one thing without restating a monorepo. Reverse: default `detect` to `false`.
10. **2026-10-13 · Arrays of tables are singular: `[[toolchain]]`, `[[install]]`, `[[service]]`** (Cargo's `[[bin]]` idiom). Reverse: rename before anyone commits a file.
11. **2026-10-13 · Commit/push permissions are the ordinary lists naming `tool(git.commit)` / `tool(git.push)`**; only rules naming `git.` count, so the floor `tool(*)` does not allow a push, and an unnamed action is **asked**. Reverse: dedicated keys (`[permissions.git] commit = "allow"`) or let `tool(*)` count.
12. **2026-10-13 · One bridge network per session** (`orrery-<session>`) so containers of two sessions cannot reach each other (decision 0006 §1); sidecars share the session's network namespace and answer on `127.0.0.1`. Reverse: a shared network with ICC off.
13. **2026-10-13 · Caches mount read-only by default** (the image README's contract), with `RunnerConfig::writable_caches` as the switch; installs that add to a store fail read-only. Open with the limits research.
14. **2026-10-13 · Disk quota is `StorageOpt size`, dropped silently-but-recorded (`Container::disk_quota = false`) where the driver refuses**, rather than failing the session. Reverse: refuse to start without a quota.
15. **2026-10-13 · Default limits are placeholders: 4 GiB (no swap), 2 CPUs, 1024 PIDs, 20 GiB disk.** The limits research replaces them.
16. **2026-10-13 · Unpinned versions default to the universal image's first entry** (`node 22`, `python 3.13`, `java temurin-21`, …) and Java versions are written `temurin-<major>` to match what the image preinstalls.
17. **2026-10-13 · Change counts are against the git index** (what `git diff` shows), not HEAD. Reverse: diff against HEAD for "what the session changed since it started".
18. **2026-10-13 · Every request on a pipe or WebSocket is answered by `{"t":"reply","reqId","ok","value"|"error"}`** (harness decision 0045); on HTTP the `/control` body is the `value`. Pipe readers in Rust skip replies; old third-party pipe readers would see an extra frame. Reverse: replies only when the `Hello` asks for them.
19. **2026-10-13 · A node authenticates to the relay with its node token plus an Ed25519 signature over `orrery-relay:<machine>:<nonce>`**; `/relay/verify` now also returns `public_key` (additive change in `cloud/server`). Reverse: token only.
20. **2026-10-13 · The relay removes `token` from the client's `Hello` before forwarding** (the only change it makes to a message); the node admits relayed clients on the relay's word. Confirms entry 5: `Hello.machine` is not read, the machine comes from the path `/client/<machine>/<session>`. Reverse: forward unchanged and let nodes verify cloud tokens.
21. **2026-10-13 · The relay caches token verifications for 60 s** (revocation lag up to 60 s) and drops a client more than 4096 messages behind. Reverse: shorter TTL / revoke push from the cloud.
22. **2026-10-13 · `node join <relay>` and `login <relay>` ask the relay `GET /info` for the cloud URL**; `--cloud` overrides. Reverse: require `--cloud`.
23. **2026-10-13 · Cloud config merge: a key typed on the machine wins and is never overwritten**; keys the cloud wrote are tracked in `~/.orrery/node/cloud-keys.json` and removed when the cloud drops them. Reverse: cloud wins over hand keys.
24. **2026-10-13 · Heartbeats report every session as `idle`** (the node's table does not know if a run is going). Reverse: expose run state on the hub.
25. **2026-10-13 · `orrery machines --json` / `sessions --json` print the control plane's body verbatim.** Reverse: a CLI-owned shape.
26. **2026-10-13 · Ink reaches the relay with `--endpoint wss://…/client/<machine-id>/<session>` and `--token` or `ORRERY_CLOUD_TOKEN`**; it does not resolve machine names itself. Reverse: read `~/.orrery/cloud.json` in Ink.
27. **2026-10-13 · cloud-init was not changed to start the node after `node join --env-file`** (a root systemd unit needs plan 07's call). Reverse: add `orrery node up --install` (or a system unit) to cloud-init.
28. **2026-10-13 · The relay's tokio-tungstenite 0.24 pin matches axum 0.7's `ws`; `wss` clients verify with `rustls-platform-verifier` 0.7** (already in the tree via reqwest). Reverse: webpki roots.
29. **2026-10-13 · The control plane never pushes work into a machine; it queues node commands** (`start_session`, `stop_session`, `restart`) that the node fetches with its node token, woken by the relay's `/hint {what: "commands"}`; the heartbeat answer carries `pending_commands` for a node that missed the hint. A command not picked up in 10 minutes fails, and so does its session row. Reverse: a control frame over the relay socket.
30. **2026-10-13 · A session's first message is stored only sealed by the vault** (the account's data key, bound to the command id), opened only for the node, and erased on acknowledgement or expiry. Reverse: send it over the relay once the client attaches.
31. **2026-10-13 · `notify.*` is a config section of the control plane's own**: user layer only, never delivered to a node, fixed names (`needs`, `done`, `failed`, `digest`, `quiet`, `quietStart`, `quietEnd`, `utcOffset`). "Needs you" still comes through quiet hours (the web app's copy). Reverse: deliver it and let the node decide.
32. **2026-10-13 · Display currency is a fixed-rate table** (EUR, USD, GBP, CHF, CAD, JPY), per account (`PATCH /me`); storage and billing stay EUR and every converted figure carries `approximate: true`. Reverse: bill in the person's currency with Stripe prices per currency.
33. **2026-10-13 · Stripe: one subscription per instance, anchored on the 1st and prorated, cancelled (prorated, invoiced now) on destroy; a card must be on file before an instance when Stripe is on** (402 `card_required`), added through Checkout in setup mode and reported by `payment_method.attached`. Reverse: `default_incomplete` subscriptions confirmed in the browser.
34. **2026-10-13 · Every instance gets its own Hetzner firewall** (no inbound rule; port 22 only when owner SSH keys are set), deleted with the instance; `HETZNER_FIREWALL_ID` is now an extra one. SSH keys go into cloud-init with passwords off. Reverse: one shared firewall.
35. **2026-10-13 · CSRF is a signed double submit**: `orrery_csrf` = HMAC(session) under a key derived from the master key, sent back as `X-CSRF-Token` on cookie-authenticated writes; bearer calls are exempt. The web app must send it (not done yet). Reverse: SameSite=Strict session cookie plus an Origin check.
36. **2026-10-13 · Rate limits are in memory, per process**: a token bucket per client address and route group (magic link, GitHub, pair start, pair decide, node auth, join), 20/min by default; behind Caddy the address is the last `X-Forwarded-For` hop. One server process is the supported deployment. Reverse: a shared store when scaling out.
37. **2026-10-13 · Outside `CLOUD_DEV`, no SMTP means email sign-in is off** (it says how to turn it on) rather than links in the log, and `HETZNER_TOKEN` without Stripe refuses to start. Reverse: allow unbilled instances with an explicit flag.
38. **2026-10-13 · Web Push is written against the RFCs on `p256`/`hkdf`/`aes-gcm`**, not the `web-push` crate (its `ece` dependency brings OpenSSL). Reverse: switch to the crate if it drops OpenSSL.
39. **2026-10-13 · One image carries `orrery-cloud`, `orrery-relay` and the web app**; Caddy routes `/relay/attach/<m>/<s>` to the relay's `/client/<m>/<s>`, `/relay/*` to the relay, and refuses `/relay/hint` from outside. Reverse: two images, or the relay inside `orrery-cloud` (plan 03's "same binary").
40. **2026-10-13 · Postgres is deferred**: SQLite (WAL) with a daily `.backup` for the first release; the path (a `Store` trait, `tokio-postgres`, no workspace pin change) is in `cloud/README.md`. Reverse: do it before the hosted deployment outgrows one machine.
41. **2026-10-13 · A failed instance's server is deleted and its billing ended before `failed` is shown**, so a person never sees "failed" while something still runs or bills. Reverse: show failed first and clean up after.
42. **2026-10-13 · The web chat's relay credential is a client token the browser gets by pairing itself** (`/pair/start {kind: "client"}` → `/pair/approve` → `/pair/poll`, in one go, as the signed-in person), kept per account in `localStorage` and listed (revocable) under paired screens. The session cookie is HttpOnly and a browser cannot put a header on a WebSocket; the server has no short-lived ticket route. Reverse: a `POST /relay/ticket` (minutes-long, single session) on the server, or the relay accepting the session cookie on `/relay/attach`.
43. **2026-10-13 · The web chat checks the node's `HelloAck`**: an ack naming another session, or one with `refused`, is a failed attach, retried for up to 90 s while a just-started session reaches its node. A node holding one session answers an unknown id with that session (`Sessions::find`), which put a fresh web session's chat on the node's default session. Reverse: the node refusing unknown ids, then the check is redundant.
44. **2026-10-13 · The web app's default agent is `default`, the harness's built-in profile name**, not the design's `main`: `POST /sessions` sends `agent` and the node opens that profile, and an unknown profile has no tools. Reverse: rename the harness's built-in profile to `main`.
45. **2026-10-13 · `dev:stack` builds with cargo, then runs copies of `orrery-cloud`/`orrery-relay` from `cloud/web/.dev/bin/`**, never the shared target's files (a running exe locks them on Windows for every worktree's builds); `CLOUD_BASE_URL` is the dev server's URL so mails, redirects and pairing links land on the web app, which proxies `/api`. Reverse: `cargo run` directly.
46. **2026-10-13 · Every config write from the web app is a batch** (`PUT … {keys, delete}`), a single toggle included: one request, all or nothing, and a provider's key and model (or a removal of its whole table) land together. Reverse: one key per request.
47. **2026-10-13 · Turning quiet hours on writes `notify.quiet`, `quietStart`, `quietEnd` and `notify.utcOffset` (the browser's offset now) in one batch**; daylight-saving shifts are not followed until the window is saved again. Reverse: an IANA zone key on the server.
48. **2026-10-13 · Prices show the server's `display` figure, with `≈` when converted, and the EUR bill beside it**; the web app converts nothing itself. Reverse: show EUR only.
49. **2026-10-13 · The dev server registers the service worker as `/sw.js?dev=1`: push only, no cache** (unhashed dev bundles would be served stale). A notification for `needs` opens `?review=1`, which puts the waiting consent in the bottom sheet on any width. Reverse: no worker in dev (push untestable there).
42. **2026-10-13 · ADE-10's table is the default ("VS Code") preset, IntelliJ a short diff of it.** Ctrl+K became Show All Commands and Search Everywhere is Shift Shift (the top-bar chip says so); Go to Symbol moved from Ctrl+T to Ctrl+Shift+S (the spec gives Ctrl+T to Pull); the commit graph is Ctrl+G with Ctrl+Shift+G kept as the alt; e2e specs updated. Every clash is in `ade/docs/keys.md`. Reverse: a preset per old binding.
43. **2026-10-13 · Inside a focused terminal only Ctrl/Mod+Shift chords and Shift Shift reach the app** (per binding, not per command), so Ctrl+K, Ctrl+W, Ctrl+B, Ctrl+\ stay the shell's; the old blessed Ctrl+K-in-terminal is gone. Reverse: the per-command tty toggle in Settings → Keymap.
44. **2026-10-13 · The spec's bare `N` (Work the queue) is back, but a bare key never fires while typing, in a terminal, or from inside an open pane or file** — the regression that removed it (the queue opening from a preview) stays fixed. Alt+N stays as the alt; in the deck Alt+N is "next blocked". Reverse: drop the bare N.
45. **2026-10-13 · The deck is a face of the window, not a tab**: Deck replaces the sidebar and tabs, Full IDE brings them back; the choice is remembered per machine (`localStorage`), Full IDE by default so nothing moves for existing users. The Orchestrator overview stays a tab of the Full IDE. Reverse: open on the deck.
46. **2026-10-13 · The deck watches every harness session with one passive client each** (replay from the start), capped at 8 relayed sessions on online machines; it never starts a local node. That is what tells Needs you a prompt was answered elsewhere. Reverse: watch only the selected session and trust the cloud's `needs_you`.
47. **2026-10-13 · The ADE's cloud token lives in `<app data>/cloud/sign-in.json`, owner-only by the profile ACL on Windows (0600 elsewhere), not the OS keychain** — the same treatment as the CLI's `~/.orrery/cloud.json`, no keyring dependency. The webview gets it only for one relay socket's Hello. Reverse: a keyring crate.
48. **2026-10-13 · `harness_session_new` answers `prompted`**: true when the node took the first prompt with `sessions.new`, so the chat does not send it twice; the list-diff fallback is `false`. Reverse: always let the chat send it and never pass `prompt`.
49. **2026-10-13 · "Later" on the update toast is remembered per version** (`localStorage`), and after an update the digest opens from the version last run. Reverse: in-memory as before.
50. **2026-10-13 · Pre-existing, not changed:** `cargo clippy -p orrery-ade -- -D warnings` fails on 36 older lints outside the new modules; `e2e/goto-definition.spec.ts` "Search Everywhere · Symbols warms the index…" fails on the branch before these changes too.
51. **2026-10-13 · A container session runs `orrery serve` inside, from the node's own binary mounted read-only at `/opt/orrery`, and the node bridges it** (harness decision 0046 §3), rather than a kernel on the host executing tools in the container. On a non-Linux node `node.orrery_binary` must name a Linux build. Reverse: tools over `docker exec` from a host kernel.
52. **2026-10-13 · Only the node's user `config.toml` enters a container** (copied to `~/.orrery/config.toml` inside), never the node key or cloud tokens. Reverse: a per-session config the cloud renders.
53. **2026-10-13 · A container session works on a clone (`git clone --local`), a host session on a worktree**; both on `agent/<session>`. A worktree's `.git` names a host path the container cannot see. Reverse: mount the repository's `.git` too.
54. **2026-10-13 · `sessions.new` returns at once on a container node; a turn sent before the container is ready waits, anything else is refused with why.** Reverse: block until ready.
55. **2026-10-13 · The node watches the workspace from the host; the `serve` inside does not** (`ORRERY_NO_WATCH`). Reverse: watch inside and bridge.
56. **2026-10-13 · Git: a verb no rule names is asked, via an `ask` floor rule per verb** (`tool(*)` never allows a push); the ask is one line with the exact command and the key. Reverse: allow by default on a computer.
57. **2026-10-13 · The node runs the control plane's queued `start_session` / `stop_session` under the cloud's session id** (on hint `commands`, at start, every 5 min, and when a heartbeat answers `pending_commands`); `restart` is acknowledged as not supported yet. Reverse: the node mints ids and reports them back.
58. **2026-10-13 · `node join --env-file` also starts the node: as root on Linux a system unit (`/etc/systemd/system/orrery-node.service`, `enable --now`)**, so cloud-init runs one line. Supersedes entry 27. Reverse: cloud-init writes the unit itself.
59. **2026-10-13 · Heartbeats report each session's state from its frames** (`running`, `waiting` while consent is open, `done`, `failed`, `idle`) and an `extensions` inventory `{id, version, source}`. Supersedes entry 24.
60. **2026-10-13 · Harness releases live in `kouji-dev/orrery-releases` as `harness-vX.Y.Z`, never marked latest** (that is the ADE's `vX.Y.Z`); `harness-latest.json` is a release asset and is also committed on that repo's `main`, whose raw URL is what the installers read. Reverse: a separate releases repo, or a manifest on the landing site.
61. **2026-10-13 · Linux builds are static musl (cargo-zigbuild, zig 0.13.0), not glibc 2.31**: one binary runs on any distro and in distroless. Toolchain pinned (`RUST_VERSION` 1.95.0), `--locked`, paths remapped, deterministic archives. Reverse: glibc builds on an old runner.
62. **2026-10-13 · Release binaries carry every provider (`--features orrery-cli/providers`)**: a node takes its providers from the cloud (decision 0007) and cannot choose them at build time. Reverse: a default-features build plus a `-full` archive.
63. **2026-10-13 · Install locations: `/usr/local/bin` (root or writable), else `~/.local/bin`; Windows `~\.orreryin` on the user PATH**, never beside the ADE's `Orrery.exe`. A present binary is moved aside, never overwritten (a running node keeps its file). Reverse: `ORRERY_INSTALL_DIR`.
64. **2026-10-13 · One harness version for `orrery-cli` and `orrery-relay`**, stamped together by `pnpm release:harness`; the first bump starts from the higher of the two (relay 0.1.0). Reverse: version them apart.
65. **2026-10-13 · `install.sh` with `ORRERY_JOIN_ENV` joins, shreds the file only after a successful join, and runs `node up --install` only if the node is not running**; with no HOME (cloud-init) it uses the passwd entry, else `/root`. Cloud-init can shrink to one line (`docs/operations.md` §2; `cloud/server` change pending). Reverse: keep cloud-init's own join lines.
66. **2026-10-13 · Integrity is sha256 over HTTPS, no signature yet** (manifest and archive come from the same release). Next: sign `SHA256SUMS` (minisign/Sigstore). Reverse: n/a, to be added.
67. **2026-10-13 · The self-hosted relay is a separate image (`ghcr.io/kouji-dev/orrery-relay`, distroless static, nonroot) behind Caddy on 443 only (TLS-ALPN-01)**; Orrery Cloud's one image keeps its own relay (entry 39). Reverse: drop the separate image and document running `orrery-cloud`'s image with `--entrypoint orrery-relay`.
68. **2026-10-13 · Live changes and setup progress are drawn from one place per language: `orrery_cells::session` and `@orrery/cells` `session`** (the same rows and words, each checked against the other's strings), not a new Tier 1 element: neither is a node the host declares, so no client is refused for not drawing them (decision 0042 stays as it is). Reverse: a declared `changes` element in the UI document.
69. **2026-10-13 · "Pushed · PR #n" is read off the transcript's finished `git.push` / `git.pr` tool calls** (`gh pr create` prints the URL), not carried in `orrery.session.changes`: the body stays what the watcher knows, and a push from elsewhere is not shown. Reverse: the node adds the branch's remote state to the body.
70. **2026-10-13 · `orrery.session.setup` is folded by each client, not the stores** (the Rust store is harness/core's): ratatui's `App`, Ink's `<App>`, `ChatState.setup`, the ADE's fleet watchers. The block shows from the first event until the first turn starts; a failure stays. A client that joins after setup sees none of it unless the hub replays it. Reverse: keep `setup` in both stores and the fixtures.
71. **2026-10-13 · TUIs draw the setup and changes blocks just above the input (fullscreen: between the thread and the dock), capped to a share of the rows**, and only once the session streams changes; a local session with no watcher shows nothing. Reverse: a `/changes` overlay.
72. **2026-10-13 · `orrery-session-rail` keeps its API and gains `[machine]` (unset: read off `openIn`; `null`: none) and `(openChange)`**; a file clicked opens the newest diff of it in the chat (`ChatState.revealFile`), and the ADE also jumps to its worktree diff when the session is local and its branch is an ADE agent's (or it runs in the project's checkout). A host session on `agent/<id>` that no ADE agent holds keeps the chat's diff only. Reverse: the ADE adopts each harness worktree as an agent.
