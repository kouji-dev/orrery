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
   only to the user's own nodes. A key leaves a machine only when the person confirms it.
   (Reworded by [decision 0007](decisions/0007-providers-configured-centrally.md), then
   [0012](decisions/0012-config-syncs-both-ways.md).)
3. **Consent is answered by a person, once.** A prompt reaches every client attached to the session.
   The first valid answer wins, and every client sees it settled (harness decision 0041).
4. **Paying never changes the runtime.** An instance is priced, not a feature ([decision 0005](decisions/0005-instances-and-pricing.md)).
   Every machine, bought or owned, runs the same `orrery node`.
5. **The wire is AG-UI, and it is all the relay carries.** Between node and client, frames are the
   harness's own, unchanged. The relay moves a session's stream and nothing else: no configuration,
   no keys, no files ([decision 0007](decisions/0007-providers-configured-centrally.md) §3).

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
| [0010](decisions/0010-one-design-system-library.md) | One design system, shipped as `@orrery/styles` + `@orrery/ui`, used by every front end | accepted |
| [0011](decisions/0011-agent-mode-is-the-harness.md) | Agent mode is the Orrery Harness (chat, any machine); IDE mode is any CLI on a worktree; both call their items sessions | accepted |
| [0012](decisions/0012-config-syncs-both-ways.md) | A joined machine's configuration syncs with Cloud both ways; conflicts asked per key | accepted |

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
