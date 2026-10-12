# Release readiness

The checklist the platform is measured against before it is called usable in production, and the
log of decisions taken during the build without asking (so they can be reviewed in one place).
Updated as the build advances; a box is ticked only when the thing is verified, not when it is written.

Status legend: ✅ verified · 🟡 built, not verified end-to-end · ❌ missing · ⏭ deliberately out of the first release

## 1 · Harness node (plans 01, 07)

| Check | State | Evidence |
|---|---|---|
| `orrery node up/down/status`, survives logout, restarts on boot (Windows task, systemd, launchd) | 🟡 | plan 01 agent; tests `orrery-cli` node |
| Many sessions per node; `Hello.session`; `sessions.list` | 🟡 | |
| Token auth; loopback without token for the local TUI; refusal message tells how to get a token | 🟡 | |
| Pipe clients answer consent; late-join snapshot to the joiner only; store fallback | 🟡 | |
| `orrery attach [machine/]session` interactive, same renderer as bare `orrery` | 🟡 | |
| `run -p` / `--json` unchanged | 🟡 | targeted tests |
| Node joins a relay and reconnects with backoff | 🟡 | `orrery node join` (device code / `--env-file`), signed challenge; `orrery-relay` tests/relay.rs (drop + reconnect), `orrery-cli` tests/cloud.rs; not done by hand |
| Node fetches its config (providers, extensions, agents, permissions) from the control plane | 🟡 | `/node/config` merged into `~/.orrery/config.toml` (hand keys kept, 0600); at join, every 5 min, on relay hint; `orrery-config` cloud tests, `orrery-cli` tests/cloud.rs against a mock cloud |
| Session runner: container per session from `orrery-universal`, limits, workspace mount | 🟡 | `orrery-runner` library; Docker test (`ORRERY_RUNNER_DOCKER=1`) passes on Docker 29 with the alpine stand-in; not wired into `orrery node` |
| Environment detection → manifest; `.orrery/environment.toml`; cache layer | 🟡 | `orrery-runner` detect/manifest tests; cache commit + reuse in the Docker test; not run against the real universal image |
| Live file changes streamed to clients | 🟡 | producer only: `orrery-runner::watch` (`orrery.session.changes`); node and clients not wired |
| Permissions `commit` / `push` honoured by the git tools (consent per key) | 🟡 | `orrery-runner::git_policy` decides; git write tools do not exist yet |

## 2 · Relay (plan 02)

| Check | State | Evidence |
|---|---|---|
| WebSocket listener in `orrery-transport`, one frame per message | 🟡 | `listener/ws.rs` (`/ws` on the node's HTTP port), reply frame on ws + pipe; `orrery-transport` tests/ws.rs |
| `orrery-relay` binary: routes client ↔ (machine, session); presence to the control plane | 🟡 | `orrery-relay` tests/relay.rs (mock cloud); real `attach machine/session -p` through it in `orrery-cli` tests/cloud.rs |
| TLS (behind a reverse proxy or built in); RELAY_TOKEN to the control plane | 🟡 | built-in TLS (`RELAY_TLS_CERT/KEY`) built, untested; RELAY_TOKEN on `/relay/*` exercised against a mock |
| Two clients on one session through the relay see each other's turns; consent first-answer-wins | 🟡 | in-process: `relay_two_clients_one_turn_consent_from_the_other`; not yet two real terminals |

## 3 · Orrery Cloud server (plan 03)

| Check | State | Evidence |
|---|---|---|
| Sign-in: GitHub OAuth, magic link; sessions, tokens | 🟡 | `cloud/server` tests (mock providers) |
| Device-code pairing; node identities | 🟡 | |
| Machines registry, presence, session summaries | 🟡 | |
| Config + vault, delivered only to node tokens, audited | 🟡 | |
| Instances: sizes, create → ready, power, destroy (Hetzner behind a trait) | 🟡 | mock provider only |
| Billing: line items, total, next invoice | 🟡 | Stripe mock only |
| Real SMTP sender for magic links | ❌ | |
| Real Hetzner calls tested against the API (one manual run with a token) | ❌ | needs HETZNER_TOKEN |
| Real Stripe (customer, subscription per instance, webhook) | ❌ | |
| Real Web Push (VAPID, payload encryption) | ❌ | |
| Postgres for the hosted deployment; migrations run on deploy | ❌ | SQLite only |
| Deploy: container image, env, TLS, backups, health endpoint | ❌ | |
| Rate limiting, CSRF on cookie routes, secure cookie flags, CORS for the web app | ❌ | review |

## 4 · Orrery Cloud web app + phone (plans 03, 06)

| Check | State | Evidence |
|---|---|---|
| Every screen of `CloudApp-00-Prototype` built on kouji-ui, graphite + paper | 🟡 | agent B |
| Chat mounted (`@orrery/chat`) over the relay WebSocket | ❌ | needs relay |
| Phone layout + PWA manifest + service worker | 🟡 | |
| Push subscription + "needs you" notification received on a phone | ❌ | |
| Sign-in and pairing pages against the real server | ❌ | |
| e2e against mocked API | 🟡 | |

## 5 · ADE (plan 05)

| Check | State | Evidence |
|---|---|---|
| New design applied (shell, components, motion, keys, Paper theme) | 🟡 | agent C |
| Chat panel on `@orrery/chat`, attached to a local node started by the ADE | 🟡 | |
| Attach to a relayed machine from settings | ❌ | needs relay |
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
| Secrets never logged; vault master key from env/KMS; key rotation documented | ❌ | review |
| Threat review: node token theft, relay abuse, instance egress | ❌ | |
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
