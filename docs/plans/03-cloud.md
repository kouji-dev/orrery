# 03 · Orrery Cloud: control plane = web app

## Target

One product, self-hosted or hosted ([decision 0002](../decisions/0002-the-control-plane-is-the-web-app.md)):
- your machines, with their state, sessions, extensions and agents;
- new cloud machines, created from a GitHub repo;
- the same chat as every other client (the chat lands in [`plans/06`](06-phone.md)).

## Today

Nothing. The ADE's Angular + kouji-ui stack (`ade/package.json`: Angular 22, `@kouji-ui/*`) is the
model for the UI.

## New

`cloud/`:
- **The server:** Rust axum, in the same binary as the relay when self-hosted. SQLite when
  self-hosted, Postgres when hosted.
- **The web app:** Angular + kouji-ui.

## Work

- [x] Accounts and sign-in: GitHub first-class, email magic link; passkeys later (decision 0008) — server: `cloud/server` (web screens in `cloud/web`; SMTP through lettre, `SMTP_URL`/`SMTP_FROM`, tested on a recording transport; without SMTP, outside dev, email sign-in is off and says so)
- [x] Device-code pairing for machines and clients — server: `cloud/server` (RFC 8628 shape, ed25519 node identity; the `orrery node` side is plan 01)
- [x] Machine list: state, OS, repos, providers, sessions; start, attach and stop a session; instances show their monthly price — done; also run behind Caddy TLS in the hosted compose (`docs/stack-walkthrough.md`, readiness §3) — server: registry, presence, session summaries and instance price done in `cloud/server`; start/attach/stop go through the relay (plan 02). Web (`cloud/web`): machine cards, sessions table, machine detail (power off/on, destroy), New session dialog and the session view on `@getorrery/chat` done. Server now has `POST /sessions` (→ `attach_url` `/relay/attach/<machine>/<session>`, routed by Caddy to the relay's `/client/…`), `POST /sessions/:m/:s/stop`, `POST /machines/:id/restart`, node commands (`GET /node/commands`, ack) woken by the relay's `/hint`, and machine/session metadata (extensions + versions, uptime, latency, location, branch, model, tokens, cost, open-in). The web app sends `X-CSRF-Token` and uses all of them: New session posts `/sessions` and opens the chat at `attach_url`; machine detail stops sessions and restarts the node. Verified against the real server, relay and a node (`cloud/web/e2e/real-stack.spec.ts`: pair, start, chat, consent). Start, stop and restart verified on a real node with the real binaries ([`docs/stack-walkthrough.md`](../stack-walkthrough.md), harness decision 0047: the node now restarts itself); `attach_ws_url` (absolute) and `POST /relay/ticket` (a 60 s token for one machine/session) added for the web app
- [x] Extensions, agents and **providers** per machine, and in the user layer: show and edit `config.toml` keys; every edit writes a key (harness decision 0003) — server API in `cloud/server`; UI in `cloud/web` (pending diff before save, masked keys, permissions ask/allow/deny)
- [x] **Install from a source, on the selected machine.** Extensions & agents → "Install from a source"
  runs `orrery install <source>` on that machine and shows its output, its error or what landed; the
  machine's extension list then shows it.
  - *Path:* the web app posts `POST /machines/:id/extensions/install {source}`; the server queues an
    `install_extension` node command and wakes the node through the relay's `/hint {what: "commands"}`
    (the channel `start_session`, `restart` and a config edit's hint already use). The node fetches it
    over its own authenticated HTTPS channel, marks it `running` with its first progress line
    (`POST /node/commands/:id/progress`), runs **its own binary's** `orrery install <source>` (the same
    code a person runs: registry pins, supply-chain checks, the managed layer, the ledger), posts the
    output as it comes, and acknowledges with the result and its fresh extension inventory. The web
    app polls `GET /machines/:id/commands/:cid`.
  - *Impact check.* Levels: extensions (harness), the control plane's node commands. Platform
    invariants: §4.1 nodes dial out (the node fetches; nothing reaches into it) — kept. §4.2 secrets —
    a source is not a secret, and a source carrying credentials (`https://user:token@…`) is refused
    with the fix (the machine's git credential helper), so no secret is stored or shown — kept.
    §4.3 consent — a remote install never passes `--yes`: the grant diff's requests are denied by
    default, exactly as `orrery install` without a terminal does, and the denial lines reach the web
    app with the fix (re-run with `--yes` on the machine); nothing is granted without the person on
    the machine — kept. §4.5 the relay carries only the AG-UI stream — it carries a wake hint, as
    today; the source, output and result go to the control plane, never through the relay — kept.
    Harness §4 invariants 1–2 (capabilities by token, no secret in an extension) are the installer's
    and unchanged. Decisions: platform 0002 §2 ("extension management per machine") is what this
    builds; harness 0003 — an install is a package under `~/.orrery/extensions/`, **not a config
    key** (the CLI writes none either), so the web app writes no key; enabling it stays
    `[extensions.<id>] enabled` through the pending change; both routes stay equal (`orrery install`
    on the machine does the same). Harness 0042 — a client package that fails conformance is refused
    by the same installer, and the refusal is what the web app shows. No conflict.
  - *UX.* "Install from a source" is the list's primary action; it opens a row with the source field
    and "Install on <machine>" (primary). While it runs: the button loads, the node's lines stream in
    a log (capped at 200 lines). Failed: the node's message, which names the fix. Done: a toast, the
    log kept, and the new row in the list. Offline machine, or the user layer selected: the button is
    disabled and the reason is written next to it (a disabled button shows no tooltip). A node too
    old for the command says to update it.
  - *DX / modes.* The three routes are in `cloud/server/README.md`. Interactive: the web app; the CLI
    `orrery install` is unchanged. Non-interactive: the node's side is the real binary under
    `orrery node run`, tested from `orrery-cli/tests/cloud.rs` against the mock control plane.
  - *Verified:* `orrery-cloud --test production install_from_a_source`, `orrery-cli --test cloud
    the_node_installs_an_extension_the_cloud_queued`, `cloud/web/e2e/install-extension.spec.ts` (mocked,
    4/4) and `real-stack.spec.ts` step 7 (real server, relay and node, a local package; 3/3).
- [x] Vault for provider keys (envelope encryption) and config sync to the user's nodes (decision 0007) — server: `cloud/server` (`GET /api/v1/node/config`, audited); the node fetching it is plan 01
- [x] Provisioner → moved to [`plans/07`](07-cloud-instance.md)
- [ ] Push service for the phone ([`plans/06`](06-phone.md)) — server: subscriptions and the "needs you" notify done in `cloud/server`; real Web Push in `cloud/server` (`webpush.rs`: RFC 8291 `aes128gcm` + RFC 8292 VAPID, tested by decrypting against a mock push service; 404/410 drop the subscription; `notify.*` settings and quiet hours honoured). Web: installable PWA (manifest, service worker shell with a `push` handler, phone layout) in `cloud/web`; the web app subscribes with the key from `GET /api/v1/push/vapid` (Settings → Notifications) and saves `notify.*` in one batch with the quiet-hours window; a push delivered to the worker opens the session's consent sheet (Chrome emulation, `e2e/push.spec.ts`); not received on a phone yet
- [x] Billing: monthly per instance (decision 0005); teams later — server: `cloud/server`, Stripe behind `BillingProvider` (`stripe.rs`: customer, a subscription per instance anchored on the 1st, cancel on destroy, card on file through Checkout, signed webhook), tested against a mock Stripe; display currency per account
- [x] Deploy: one image (`cloud/Dockerfile`: server + relay + web app), `cloud/docker-compose.yml` (Caddy TLS, daily SQLite backup), runbook `cloud/README.md`, CI `.github/workflows/cloud.yml` — image built and smoke-run locally (healthcheck, web app, API); not deployed on a real host yet

## Depends on

[02 · Relay](02-relay.md).

- [x] Web app (`cloud/web`): every screen of `design/CloudApp-00` (shell, Machines, Session, Extensions & agents, Add a machine, Settings, Ctrl K, New session, toasts), sign-in (GitHub, magic link) and device-code approval (`/pair`); graphite and paper; the phone layout of `design/PhoneApp-00` in the same app

## Done when

- **Self-hosted binary:** pair a machine, see its sessions, start one, and edit a config key in the UI.
  That machine's `config.toml` must change the same way a hand edit would.
- **Provisioner:** a test repo becomes a running machine that shows up in the list and runs a fixture
  session.
- Every screen is checked loading, empty, failed and at phone width.
