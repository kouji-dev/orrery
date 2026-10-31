# 16 · Deploy everything on getorrery.dev

Decisions [0029](../decisions/0029-getorrery-dev-three-hosts.md),
[0030](../decisions/0030-pooled-tier-by-default-dedicated-machines-paid.md) and
[0031](../decisions/0031-billed-by-agent-time.md), settled with the owner on 2026-10-31. The owner's
step-by-step runbook stays [`go-live.md`](../go-live.md); how each part ships (harness, ADE, sites,
Cloud) is [`deployment.md`](../deployment.md); this plan is the order and the hosting.

## Target

- `getorrery.dev` and `cloud.getorrery.dev` serve the sites; `app.getorrery.dev` serves the Cloud app,
  its API, the relay and the phone PWA.
- The harness and the ADE release to `orrery-releases` and install from `getorrery.dev`.
- Cloud agents run in the pooled tier; dedicated machines are the VPS tier.
- Deployment costs stay within the budget below.

## Today

- The site deploys to Render from `landing/` (`render.yaml`, `.github/workflows/deploy-landing.yml`),
  at `orrery.kouji.dev`.
- The harness releases from `harness-release.yml` (Linux x64/arm64, Windows x64, macOS arm64) to
  `orrery-releases`; the ADE releases from `kouji-dev/orrery-ade` (`release.yml`, Windows only,
  unsigned; macOS parked).
- Cloud runs from `cloud/docker-compose.yml` (server, relay, Caddy, backup) or `deploy/helm/orrery`;
  neither is deployed. The Cloud workflows run by hand (decision 0027 §2).
- Nothing is signed for Windows or macOS.

## Hosting and cost

| Unit | Host | Cost / year (list prices, October 2026) |
|---|---|---|
| `getorrery.dev`, `cloud.getorrery.dev` | Render static sites (never sleep, free) | $0 |
| Domain | Hostinger | ~$19 |
| Harness, ADE, extension packs | GitHub Releases on `orrery-releases` (no total size or bandwidth limit; 2 GiB per file) | $0 |
| CI | GitHub-hosted runners inside the free allowance (decision 0027) | $0 |
| `app.getorrery.dev` (control plane + relay) | [Fly.io, 1–2 machines + a volume] or a VPS (OVH VPS-1 ~$50, Hetzner CX23 ~€72) | ~$80–165 |
| Pooled tier (agents) | [k3s on Hetzner] or a managed Kubernetes running `deploy/helm/orrery` | Paid by agent time (decision 0031) |
| Dedicated machines | Hetzner VPS per account (`cloud/sizes.toml`) | Paid by the account |
| macOS signing (optional) | Apple Developer Program | $99 |
| Windows signing (optional) | Azure Artifact Signing (needs a company) | ~$120 |
| Magic-link mail, off-site backups | Resend free tier, Cloudflare R2 free tier | $0 |

## Work

### 1 · Domain and sites (decision 0029)
- [ ] DNS for getorrery.dev: apex and `cloud.` → Render; `app.` → the Cloud deployment; SPF, DKIM,
      DMARC for mail.
- [x] Render: custom domain `getorrery.dev` (+ `www`, redirected to the apex) on `orrery-landing`
      (2026-10-31). `orrery.kouji.dev` stays on the same site and serves the same files rather than a
      301: the workspace's two included custom domains are used, a redirect site would need a third.
      Canonical links already name getorrery.dev. `cloud.getorrery.dev` waits for the Cloud landing.
- [x] `landing/install.sh`, `landing/install.ps1`, the site, `docs-site/`, the mockups and the registry
      index URL move to getorrery.dev; `node scripts/site/build-docs.mjs` passes. `cloud/`
      (`CLOUD_INSTALL_URL`, the web app's install commands and their tests) still names
      orrery.kouji.dev, which keeps serving: it moves when Cloud work resumes.
- [ ] The Cloud landing at `cloud.getorrery.dev` from the CloudLanding mockups (go-live D2).

### 2 · Releases
- [ ] Merge `feat/harness_claude-0917` into `main` after the ADE's 0.24.10 bridge (go-live D3).
- [ ] An Actions spending limit as insurance (go-live C1).
- [ ] Harness release `harness-vX.Y.Z` to `orrery-releases`; the install scripts read
      `harness-latest.json` (go-live C2).
- [ ] ADE: a Linux build (AppImage, .deb) in `orrery-ade`'s `release.yml`; macOS stays parked until
      the Apple account exists.

### 3 · Control plane on app.getorrery.dev
- [ ] Pick the host (open question 1), then deploy with `CLOUD_DOMAIN=app.getorrery.dev`, TLS, the
      daily backup and its off-site copy (go-live A1–A3).
- [ ] Accounts: GitHub OAuth, SMTP, Stripe test mode, VAPID keys (go-live B1, B2, B4, B5).
- [ ] Images built on the deployment host, not pushed to ghcr.io from a private repository (decision
      0027 §2).

### 4 · Pooled tier (decision 0030)
- [ ] Pick where the cluster runs (open question 2); install `deploy/helm/orrery` with gVisor, the
      NetworkPolicy per session and the warm pool (`deploy/README.md`).
- [ ] One Cloud agent end to end on the fixture provider: a session in a fresh pod, hibernate, resume
      elsewhere, user B sees nothing of user A (plan 13 "Done when", on the real cluster).
- [ ] The guards of decision 0030 §5 live (plan 17) before Stripe goes live.

### 5 · Dedicated machines
- [ ] `cloud/sizes.toml` checked against orderable Hetzner types (the CX plans were shown as not
      available from August 2026); one real dedicated machine end to end (go-live B3).

## Depends on

[13 · Pooled cluster](13-pooled-cluster.md), [15 · The ADE in its own repository](15-ade-in-its-own-repository.md),
[17 · Agent-time metering and the guards](17-metering-and-guards.md).

## Done when

- `curl -fsSL https://getorrery.dev/install.sh | sh` installs the released harness;
  `orrery login https://app.getorrery.dev/relay` signs in.
- A Cloud agent started from the phone runs in the pool, its minutes appear on the account, and its
  consent prompt is answered from the phone.
- A dedicated machine is bought, used and destroyed, with its invoice lines right.

## Open questions

1. Control plane host: Fly.io (least to secure) or a VPS (cheapest)?
2. Pooled tier: k3s on Hetzner, or a managed Kubernetes with the same chart? EU only at launch?
3. Sign for macOS ($99/year) at launch, or keep macOS parked?
