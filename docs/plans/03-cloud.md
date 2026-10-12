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

- [x] Accounts and sign-in: GitHub first-class, email magic link; passkeys later (decision 0008) — server: `cloud/server` (web screens in `cloud/web`; SMTP sender not wired, mail goes to the log)
- [x] Device-code pairing for machines and clients — server: `cloud/server` (RFC 8628 shape, ed25519 node identity; the `orrery node` side is plan 01)
- [ ] Machine list: state, OS, repos, providers, sessions; start, attach and stop a session; instances show their monthly price — server: registry, presence, session summaries and instance price done in `cloud/server`; start/attach/stop go through the relay (plan 02)
- [x] Extensions, agents and **providers** per machine, and in the user layer: show and edit `config.toml` keys; every edit writes a key (harness decision 0003) — server API in `cloud/server`; UI in `cloud/web`
- [x] Vault for provider keys (envelope encryption) and config sync to the user's nodes (decision 0007) — server: `cloud/server` (`GET /api/v1/node/config`, audited); the node fetching it is plan 01
- [ ] Provisioner → moved to [`plans/07`](07-cloud-instance.md)
- [ ] Push service for the phone ([`plans/06`](06-phone.md)) — server: subscriptions and the "needs you" notify done in `cloud/server`; real Web Push (VAPID + payload encryption) still behind `LogPush`
- [x] Billing: monthly per instance (decision 0005); teams later — server: `cloud/server`, Stripe behind a trait (mock only, see plan 07)

## Depends on

[02 · Relay](02-relay.md).

## Done when

- **Self-hosted binary:** pair a machine, see its sessions, start one, and edit a config key in the UI.
  That machine's `config.toml` must change the same way a hand edit would.
- **Provisioner:** a test repo becomes a running machine that shows up in the list and runs a fixture
  session.
- Every screen is checked loading, empty, failed and at phone width.
