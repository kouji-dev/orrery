# Orrery platform — vision, parts, decisions

**Read this first.** It says what the platform is for, which parts make it up, what every part must keep,
and where each decision is recorded.

---

## 1 · Target

**Orrery is a harness creator that runs anywhere.** You build an agent harness once, as in
[`harness/docs/vision.md`](../harness/docs/vision.md). It then runs on any machine you own, or on a
cloud machine the platform creates for you. You follow it and answer it from whichever screen is in
front of you: the terminal, the desktop app, the browser or your phone.

- **One runtime.** Every machine runs the same `orrery node`. The cloud adds machines; it does not add
  a second runtime.
- **One session, every screen.** A session is the same on the TUI, the ADE, the web app and the phone.
  A reply or a consent answer from any of them shows on all of them.
- **Yours to host.** Everything can be self-hosted. Orrery Cloud is the same software, run for you.

## 2 · The parts

| Part | Product | What it is | Today | Plan |
|---|---|---|---|---|
| **Node** | Orrery Harness | The `orrery` runtime as a long-running daemon. One per machine, many sessions | `orrery serve`: one session, foreground, no auth | [`plans/01`](plans/01-node.md) |
| **Relay** | Orrery Harness / Cloud | Joins clients to sessions on any machine. Nodes dial out to it | — | [`plans/02`](plans/02-relay.md) |
| **Orrery Cloud** | Orrery Cloud | The control plane, which is also the web app: accounts, machines, provisioning, extensions, agents, chat | — | [`plans/03`](plans/03-cloud.md) |
| **Cloud instance** | Orrery Cloud | A VPS we provision for the user, priced monthly, running `orrery node`; sessions run in containers on it | — | [`plans/07`](plans/07-cloud-instance.md) |
| **TUI** | Orrery Harness | ratatui and Ink, attaching to any session on any machine | Local only; `attach` is watch-only | [`plans/04`](plans/04-tui.md) |
| **ADE** | Orrery ADE | The desktop app: Agent mode (harness sessions as a chat, decision 0011) and IDE mode (any CLI agent in a terminal) | Terminals only, no harness | [`plans/05`](plans/05-ade.md) |
| **Phone** | Orrery Cloud | The web app installed as a PWA, with push notifications | — | [`plans/06`](plans/06-phone.md) |

How they connect: [`architecture.md`](architecture.md).

## 3 · Principles

1. **Machines are added, never special.** Your PC, a friend's server and a cloud VPS all run the same
   node, enrolled the same way. The platform only creates *more* of them.
2. **A machine is its config.** Each node runs on its own `config.toml` (providers, agents, permission
   policy, extensions), plus your user layer synced from your account. This is harness decision 0003
   carried across machines.
3. **Clients render; they don't decide.** The harness declares the UI. Every client, the web and the
   phone included, draws it through the SDK and passes the conformance fixtures (harness decisions
   0037, 0042).
4. **Same code, self-hosted or hosted.** Orrery Cloud is a deployment and a plan, never a fork.

## 4 · Invariants

What every part keeps. Changing one takes a decision that names it.

1. **Nodes dial out.** A machine never opens an inbound port to be reachable.
2. **Secrets are never readable by the relay.** The control plane stores them encrypted and hands them
   only to the user's own nodes. A key leaves a machine only for a Cloud the person joined that
   machine to; joining is the consent.
   (Reworded by [decision 0007](decisions/0007-providers-configured-centrally.md), then
   [0012](decisions/0012-config-syncs-both-ways.md), then [0022](decisions/0022-config-syncs-automatically.md).)
3. **Consent is answered by a person, once.** A prompt reaches every client attached to the session.
   The first valid answer from a client holding the grant wins, and every client sees it settled
   (harness decisions 0041, 0058). A flow's question is answered by the client that asked it.
   (Reworded by [decision 0016](decisions/0016-the-requester-answers.md).)
4. **Paying never changes the runtime.** An instance is priced, not a feature ([decision 0005](decisions/0005-instances-and-pricing.md)).
   Every machine, bought or owned, runs the same `orrery node`.
5. **The wire is AG-UI, and it is all the relay carries.** Between node and client, frames are the
   harness's own, unchanged. The relay moves a session's live stream and nothing else: no configuration,
   no keys, no files ([decision 0007](decisions/0007-providers-configured-centrally.md) §3). A joined
   node replicates the stored session to the control plane over its own channel
   ([decision 0013](decisions/0013-cloud-keeps-every-session.md)).

## 5 · Decisions

| # | Decision | Status |
|---|---|---|
| [0001](decisions/0001-one-runtime-many-machines.md) | One runtime, many machines: node, relay, control plane | accepted |
| [0002](decisions/0002-the-control-plane-is-the-web-app.md) | The control plane is the web app | accepted |
| [0003](decisions/0003-products-hosting-plans.md) | Products, hosting and plans | accepted |
| [0004](decisions/0004-build-order.md) | Build order: relay and Cloud first, with the TUI and ADE ready | accepted |
| [0005](decisions/0005-instances-and-pricing.md) | Cloud instances: provisioned VPSes, priced monthly | accepted |
| [0006](decisions/0006-sessions-in-containers.md) | A session runs in a container from one universal image | accepted |
| [0007](decisions/0007-providers-configured-centrally.md) | Providers configured in Orrery Cloud, delivered to the user's nodes | accepted |
| [0008](decisions/0008-sign-in-network-relay.md) | Sign-in, the instance's network, a TLS-only relay | accepted |
| [0009](decisions/0009-session-limits.md) | Session limits, automatic diagnosis and isolation on an instance | accepted |
| [0010](decisions/0010-one-design-system-library.md) | One design system, shipped as `@getorrery/styles` + `@getorrery/ui`, used by every front end | accepted |
| [0011](decisions/0011-agent-mode-is-the-harness.md) | Agent mode is the Orrery Harness (chat, any machine); IDE mode is any CLI on a worktree; both call their items sessions | accepted |
| [0012](decisions/0012-config-syncs-both-ways.md) | A joined machine's configuration syncs with Cloud both ways; conflicts asked per key | accepted; §2, §4 superseded by 0022 |
| [0013](decisions/0013-cloud-keeps-every-session.md) | In Cloud mode Cloud keeps every session in full: a Cloud-held lease with an epoch, a local-first outbox, a fork when the lease is lost, cursor `(epoch, entry_seq, frame_seq)`, server-side encryption per account; standalone stays local | accepted |
| [0014](decisions/0014-a-session-moves-between-machines.md) | A session moves between machines: a Cloud state machine, an encrypted workspace bundle (ref push opt-in), secret/size refusals, the handoff grant, never at mid-turn | accepted |
| [0015](decisions/0015-a-pooled-cluster-later.md) | A pooled cluster tier later: a warm pool, one fresh pod per session, state outside the pod; supersedes parts of 0005 and 0009 when it ships | accepted (later) |
| [0016](decisions/0016-the-requester-answers.md) | A flow's question is answered by its asker; consent by a client with the grant; every request names its sender | accepted |
| [0018](decisions/0018-replay-from-the-writer-cloud-when-it-is-gone.md) | A client replays from the session's writer; Cloud's log is the source only when no writer is reachable (read-only); no entry-level merge | accepted |
| [0019](decisions/0019-cloud-store-postgres-or-sqlite.md) | Cloud's store: SQLite for one replica, Postgres (`DATABASE_URL`) for many; each call one serializable transaction with retry; jobs as leased rows with reconcile; per-replica rate limits | accepted |
| [0020](decisions/0020-two-products-two-sites.md) | Two products, two sites: Orrery (harness + ADE, docs, extensions) at orrery.kouji.dev; Orrery Cloud at orrery.kouji.dev/cloud; docs in Markdown, one small build script; "Extensions" | accepted |
| [0021](decisions/0021-the-cloud-landing-is-the-landing-draft.md) | The Cloud landing is the existing LandingDraft design (Site-05 dropped); every site page is fluid (100% width) and its links navigate between artboards | accepted |
| [0017](decisions/0017-profiles-sync.md) | Profiles, MCP servers and skills join the synced configuration; a profile's `env` syncs as references only | accepted |
| [0022](decisions/0022-config-syncs-automatically.md) | A joined machine's configuration syncs automatically, last write wins, with history and Restore; joining is the confirm (supersedes 0012 §2, §4) | accepted |
| [0023](decisions/0023-the-ade-joins-its-computer.md) | The ADE joins its computer with a Cloud-issued token; a machine is joined once (keyed by node key); autostart at join; Start & continue, Move to any machine | accepted |
| [0024](decisions/0024-cloud-pushes-state.md) | Cloud pushes machine, session, lease and config changes over SSE (`GET /events`); the node heartbeats at once on a change; polling is the fallback | accepted |
| [0025](decisions/0025-a-machine-has-one-identity.md) | A machine has one identity: Cloud id, proven by the node key, checked by a host fingerprint; one machine per node home; reinstall takes over, a copied key is refused; an instance keeps its machine across rebuilds | accepted |
| [0026](decisions/0026-hosts-machines-sessions.md) | Host → machines → sessions: a host (own computer or booked instance) runs one or more machines (node homes); power and billing per host; an instance's limits shared, optional cap per machine | accepted |
| [0027](decisions/0027-repositories-and-builds.md) | Two private repositories (`orrery`: harness, Cloud, site, mockups; `orrery-ade`: the ADE) plus public `orrery-releases` and `orrery-registry` (amended by harness decision [0097](../harness/docs/decisions/0097-the-index-lives-in-orrery-releases.md): no `orrery-registry`, the extension list is `extensions.json` in `orrery-releases`); builds on GitHub-hosted runners inside the free allowance; the ADE carries a stamped copy of the shared TypeScript packages (amended by 0032: published packages); ADE packs downloaded from upstream by one generic installer | accepted |
| [0028](decisions/0028-gopls-installs-with-the-projects-go.md) | gopls installs with the user's own Go (`go install`, a clear error without it); grammars are the only ADE packs we build | accepted |
| [0029](decisions/0029-getorrery-dev-three-hosts.md) | The domain is getorrery.dev: the site at getorrery.dev, the Cloud landing at cloud.getorrery.dev, the Cloud app, API, relay and PWA at app.getorrery.dev; orrery.kouji.dev redirects (amends 0020) | accepted |
| [0030](decisions/0030-pooled-tier-by-default-dedicated-machines-paid.md) | The pooled tier is Cloud's default: people see agents, not machines; hosts shared, sandboxes never; a dedicated machine is a separate paid option; guards (allowlist, budgets, audit, abuse, image scans) before selling (amends 0005, 0015) | accepted |
| [0031](decisions/0031-billed-by-agent-time.md) | Cloud is billed by agent time, by the minute, on top of a small plan (Free, Pro with included hours); budgets on by default; own computers free; dedicated machines monthly (amends 0005 §2) | accepted; prices proposed |
| [0032](decisions/0032-sdks-on-npm-and-crates-io.md) | The SDKs are published with every harness release: eight TypeScript packages as `@getorrery/*` on npm, 14 `orrery-*` crates on crates.io, one version; the ADE depends on them instead of a copy (amends 0027 §3) | accepted |
| [0033](decisions/0033-ci-tests-run-on-main.md) | The `test` workflow runs on a push to `main` and by hand, not on pull requests; a pull request is checked locally (amends 0027 §2) | accepted |
| [0034](decisions/0034-two-brand-fills.md) | Two brand fills, named apart: `.o-fill-gradient` for the mark's colours, `.o-fill-shader` for a rare call to action (amends the Color spec's gradient line) | accepted |
| [0035](decisions/0035-agent-mode-draws-acp-agents.md) | Agent mode lists harness sessions whoever runs their loop, Orrery or another agent through ACP, always as a chat; New session gains an Agent step; rows show the agent and mark its tools as outside Orrery's rules; agents install through the harness; IDE mode unchanged (amends 0011 §1, §3 and its ACP note) | proposed |
| [0036](decisions/0036-videos-from-scripts.md) | Videos (docs clips, daily showcases, launches) are made from one `video.yaml` each in `videos/`, apart from the tests: HyperFrames, VHS, Kokoro, playwright-recast; timing is computed before recording | accepted |
| [0037](decisions/0037-video-takes-run-a-real-model.md) | Video takes run a real model (Claude Haiku 5.5 by default) on the render shell's key, a turn shown live for a fixed time; authored replies stay for a take with no model (amends 0036 §5) | accepted |
| [0038](decisions/0038-docs-clips-speak-and-every-demoable-feature-has-one.md) | Docs clips speak (a line for every caption), share one voice and one derived sound, start muted with a Sound button, and every demoable feature has one, embedded in its page in the same change; amends 0036 §6 |
| [0039](decisions/0039-the-release-gate-runs-every-test.md) | The release gate tests every harness package it lints and every TypeScript client's suite; the gate stays local; a test that fails or does not compile is fixed in the change that finds it |
| [0040](decisions/0040-the-ade-is-the-orrery-app.md) | The ADE is Orrery Desktop (first `orrery --ade`, removed by harness decision 0195): `kouji-dev/orrery-ade` freezes at its last release, fixes only; its features are rebuilt here as extensions; when the window ships, the old ADE points to it |
| [0041](decisions/0041-cloudflare-in-front-of-one-server.md) | Cloudflare in front (DNS, certificates, tunnel, off-site backups) of one small server running the compose files; customers' machines stay on Hetzner, in another project; `pnpm deploy:cloud` deploys, tests and goes back |

## 6 · Open questions

Not decided yet. Each gets a decision when settled. The proposed default is in brackets.

1. ~~Can the hosted relay read sessions?~~ Answered by [0008](decisions/0008-sign-in-network-relay.md):
   TLS only for now, the relay is trusted; end-to-end encryption may come later.
2. ~~Who runs cloud machines?~~ Answered by [0005](decisions/0005-instances-and-pricing.md): we
   provision a VPS per request and price it monthly.
3. **Two prompts at once on one session?** [Queue them. Today the second steers the turn in flight.]
4. ~~How are cloud machines isolated?~~ Answered by [0005](decisions/0005-instances-and-pricing.md) §5
   and [0006](decisions/0006-sessions-in-containers.md): users by instance, sessions by container.
5. **Teams:** whose consent counts on a shared machine? [Left for the teams plan. The wire keeps room
   for it.]
6. **Governance** for cloud sessions (who sets limits on a team's instance). Limits, automatic
   diagnosis and the isolation level are answered by [0009](decisions/0009-session-limits.md).
7. **Connectors, MCPs and skills** as one feature: how each provider's auth is handled scalably and
   securely (decision 0007 open questions).
8. **Instance sizes and prices**, and powering idle instances down (decision 0005 open questions).
