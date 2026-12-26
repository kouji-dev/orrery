# Deployment strategy: the harness, the desktop app, Cloud and the sites

How each part of Orrery ships: what it is, where it goes, what starts a release, what the pipeline
does, which secrets it needs, how it is checked and rolled back, and what it costs. Settled in
decisions [0027](decisions/0027-repositories-and-builds.md),
[0029](decisions/0029-getorrery-dev-three-hosts.md),
[0030](decisions/0030-pooled-tier-by-default-dedicated-machines-paid.md) and
[0031](decisions/0031-billed-by-agent-time.md); the build order is [plan 16](plans/16-cloud-deployment.md),
the owner's runbook [`go-live.md`](go-live.md).

## At a glance

| Part | Repository | Ships to | Started by | Cost / year |
|---|---|---|---|---|
| Harness (`orrery`, `orrery-relay`, shipped extensions) | `orrery` (private) | `orrery-releases` (public) + `getorrery.dev/install.sh` | `pnpm release:harness` → tag `harness-vX.Y.Z` | $0 |
| SDKs (`@getorrery/*`, 14 `orrery-*` crates) | `orrery` (private) | npm, crates.io | the same harness tag, after the binaries | $0 |
| ADE | `orrery-ade` (private) | `orrery-releases` + the Tauri updater (`latest.json`) | `pnpm release` / `release:patch` → tag `vX.Y.Z` | $0 ($99 with macOS signing) |
| ADE extension packs | `orrery-ade` | `orrery-releases`: one release per pack version, `index.json` on the rolling `extensions` release | `extensions.yml` by hand | $0 |
| Sites | `orrery` (`landing/`, `docs-site/`) | Render static: `getorrery.dev`, `cloud.getorrery.dev` | A `main` push under `landing/**` or `docs-site/**` | $0 (+ domain ~$19) |
| Cloud control plane (API, web app, relay, PWA) | `orrery` (`cloud/`) | `app.getorrery.dev` | By hand on the deployment host | ~$80–165 |
| Cloud pooled tier (agents) | `orrery` (`deploy/helm/orrery`) | The cluster | `helm upgrade` by hand | Paid by agent time |
| Dedicated machines | `orrery` (`cloud/server`, provisioner) | One Hetzner VPS per account | The account, from the web app | Paid by the account |

## Rules for every part

- **Releases are tags.** Nothing ships from a branch; a tag is built once, and the same artifact is
  what users get.
- **Binaries are public, code is private.** Builds run in the private repositories inside GitHub's
  free allowance and publish to the public `orrery-releases` (decision 0027). A file is under 2 GiB;
  there is no total size or bandwidth limit.
- **Every artifact is verifiable.** Harness archives carry `SHA256SUMS`; ADE updates carry a Tauri
  (minisign) signature; extension packs are pinned by sha256 in the index; images are scanned
  (plan 17).
- **Secrets live in GitHub Actions secrets or the deployment host's `.env`, never in a repository.**
  `CLOUD_MASTER_KEY` also lives off the host (a password manager): backups are unreadable without it.
- **Roll forward by default; roll back by pointer.** Each part has one file or tag that says what is
  current; moving it back is the rollback.
- **macOS minutes cost ten times Linux ones:** macOS builds only on a release that ships macOS.
- **No Actions artifacts in a release.** The free Actions storage (500 MB, counted per hour over the
  month) ran out on two installer hand-offs in October 2026 and blocked every workflow. A release
  opens a **draft** on `orrery-releases` first; each build job uploads its files into it, and the last
  job downloads them, adds the manifest and un-drafts it. Drafts are visible only to the repository's
  writers; release storage is free.

## 1 · Harness

**What ships.** `orrery` (CLI, TUI, node, `serve`) and `orrery-relay` for
`x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`, `x86_64-pc-windows-msvc`,
`aarch64-apple-darwin`, each archive with the shipped extensions; `SHA256SUMS`;
`harness-latest.json`.

**Pipeline** (`.github/workflows/harness-release.yml`):
1. `pnpm release:harness release|patch` stamps `orrery-cli` and `orrery-relay`, commits, tags
   `harness-vX.Y.Z` and pushes.
2. The tag builds every target reproducibly (pinned Rust and Zig, `--locked`, `SOURCE_DATE_EPOCH`),
   with the shipped extensions (`cargo xtask dev-extensions --shipped`).
3. Each build uploads its archive into the draft release `harness-vX.Y.Z` that `prepare` opened.
4. `publish` downloads them, writes `SHA256SUMS` and `harness-latest.json`, runs the real
   `landing/install.sh` against the real archive served locally, adds both files to the draft, then
   publishes it (never marked "latest": that is the desktop app's) and commits `harness-latest.json` to
   `orrery-releases` `main`. A dry run (`publish: false`) stops before publishing and leaves the draft;
   the next run of the same tag replaces it, and a tag already published is refused.
5. `packages` publishes the SDKs at the same version (decision 0032): `@getorrery/*` on npm
   (`scripts/release/publish-npm.mjs`), the 14 SDK crates on crates.io
   (`scripts/release/publish-crates.mjs`, dependencies first; brand-new crates are rate-limited, so the
   first release waits and retries). Both skip a version already out, so re-running finishes a
   release that failed halfway; a dry run packs and verifies without uploading.
6. The relay image is built from the same tag (`relay.yml`, by hand while Cloud is parked).

**Install.** `curl -fsSL https://getorrery.dev/install.sh | sh` and
`irm https://getorrery.dev/install.ps1 | iex` read `harness-latest.json`, verify the sha256 and
install into the user's home.

**Secrets.** `ORRERY_GH_TOKEN` (write access to `orrery-releases`), `NPM_TOKEN` (an automation token
for the `getorrery` npm org), `CARGO_REGISTRY_TOKEN` (crates.io, publish-new and publish-update).

**Checks.** The workflow's own install test; then on a clean machine per OS: install, `orrery --version`,
`orrery run -p` on the fixture provider; `orrery login https://app.getorrery.dev/relay` once Cloud is up.

**Rollback.** Point `harness-latest.json` on `orrery-releases` `main` back to the previous tag; the
broken release stays, marked as a pre-release.

**Signing.** Unsigned for now. Windows signing needs a company (Azure Artifact Signing, ~$120/year);
macOS notarization needs the Apple Developer Program ($99/year). Linux archives are covered by
`SHA256SUMS`; a GPG signature on it is free.

## 2 · ADE

**What ships.** Windows x64 (NSIS + MSI) with signed updater files; macOS parked until there is an
Apple identity; Linux not built yet (plan 16 adds AppImage and .deb).

**Pipeline** (`orrery-ade/.github/workflows/release.yml`):
1. `pnpm release` / `pnpm release:patch` (`scripts/release/bump.mjs`) bumps `package.json` and
   `tauri.conf.json`, commits and tags `vX.Y.Z`; a dispatch does the same on `main`.
2. `prepare` opens the draft release `vX.Y.Z` on `orrery-releases` with the notes; one build per OS
   with `TAURI_SIGNING_PRIVATE_KEY` (the updater signature) uploads its installers and `.sig` files into it.
3. `publish` downloads them, `make-latest-json.mjs` writes `latest.json` (Windows; macOS optional).
4. It adds `latest.json`, publishes the release marked "latest", and appends `changelog.json`. The
   `.sig` files stay on the release: they are the same signatures `latest.json` carries.
5. `publish-changelog.yml` (by hand) bakes the changelog into the site and redeploys Render.

**Update.** Installed apps read `orrery-releases/releases/latest/download/latest.json`; that path never
moves (decision 0027 §1).

**Extension packs.** `extensions.yml` builds the grammar packs, creates one release per pack version
(`ext-<id>-v<version>`), and merges `index.json` on the rolling `extensions` release. Runtimes and
language servers point at upstream downloads with our sha256.

**Secrets.** `ORRERY_GH_TOKEN`, `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`,
`RENDER_API_KEY`. Lose the Tauri key and installed apps can never update again: keep a copy off GitHub.

**Checks.** Install the new version on a clean Windows; update from the previous version through the
updater; Agent mode runs on the harness installed from `getorrery.dev`.

**Rollback.** Mark the previous release "latest" on `orrery-releases`: `latest/download/latest.json`
then serves it. Apps already updated stay until the next release; ship a patch rather than a downgrade.

**Shared code.** The desktop app builds from its stamped copy of `orrery`'s TypeScript packages
(`vendor/orrery/`, `scripts/sync-orrery.mjs`). Sync before a release that needs a harness change, and
release the harness first.

## 3 · Sites

**What ships.** `getorrery.dev` (home, docs, extensions, changelog, `install.sh`, `install.ps1`) and
`cloud.getorrery.dev` (the Cloud landing), one static build.

**Pipeline.** A `main` push touching `landing/**`, `ui/styles/**`, `docs-site/**` or `scripts/site/**`
runs `deploy-landing.yml`, which calls the Render API; Render builds with
`node scripts/landing-styles.mjs && node scripts/site/build-docs.mjs` (fails on a broken link).

**Hosting.** Render static sites: served from a CDN, never asleep, free. `orrery.kouji.dev` serves
the same site as `getorrery.dev` (a 301 would need a third custom domain; plan 16 §1), so old install
commands keep working.

**Secrets.** `RENDER_API_KEY`.

**Rollback.** Redeploy the previous commit from the Render dashboard.

## 4 · Cloud

Cloud has three parts that deploy on their own: the control plane, the pooled tier where agents run,
and dedicated machines.

### 4.1 · Control plane: `app.getorrery.dev`

**What ships.** One image (`cloud/Dockerfile`): `orrery-cloud` (API and web app, serving the PWA) and
`orrery-relay`; plus Caddy for TLS and the backup service (`cloud/docker-compose.yml`), or the same
image through `deploy/helm/orrery` when it runs with the pool.

**Where.** [Fly.io: the image, a volume for SQLite, secrets in Fly] or a VPS with Docker Compose.
Decided in plan 16 (open question 1). One replica on SQLite; more replicas need Postgres
(decision 0019).

**Release.**
1. Tag the harness first: the relay and the instance installer use the released harness.
2. Build the image on the deployment host (not pushed to ghcr.io from a private repository:
   decision 0027 §2).
3. Deploy: `docker compose -f cloud/docker-compose.yml up -d --build --wait` (VPS) or a deploy of the
   same image (Fly). Shutdown drains: `/readyz` turns 503, in-flight requests finish
   (`CLOUD_DRAIN_*`).
4. Database migrations run at start (`cloud/server/migrations`), forward only; take a backup before.

**Secrets** (`cloud/.env.example`): `CLOUD_MASTER_KEY`, `RELAY_TOKEN`, `CLOUD_METRICS_TOKEN`,
`GITHUB_CLIENT_ID`/`_SECRET`, `SMTP_URL`, `VAPID_*`, `STRIPE_SECRET_KEY`, `STRIPE_WEBHOOK_SECRET`,
`HETZNER_TOKEN`.

**Checks.** `curl https://app.getorrery.dev/readyz` → `{"ok":true,"database":"ok"}`;
`/relay/info` names the cloud; sign-in with GitHub and with a magic link; `orrery node join` and
`orrery attach` through the relay; `/metrics` with the bearer token (`docs/operations.md`).

**Backups.** At start and daily, 14 kept, plus an off-site copy (Cloudflare R2 free tier); restore
drilled from `cloud/README.md` "Backups".

**Rollback.** Redeploy the previous image tag. A migration that cannot go back is restored from the
backup taken before the release.

### 4.2 · Pooled tier: where Cloud agents run (decision 0030)

**What ships.** The Helm chart `deploy/helm/orrery`: the node with `node.sessions = "k8s"`, the warm
pool, one fresh pod per session (universal image, gVisor `runtimeClass`, NetworkPolicy, per-session
Secret and volume), hibernation to object storage.

**Where.** [k3s on Hetzner] or a managed Kubernetes running the same chart (plan 16 open question 2).
`deploy/README.md` is the install runbook (kubelet `pod-max-pids`, CSI volumes, ingress, the
`orrery-env` Secret).

**Release.**
1. The universal image: `universal-image.yml` (monthly tag `YYYY.MM`) or a build on the cluster;
   scanned before use (plan 17).
2. The node image follows the harness tag (`node-image.yml`): pods copy `orrery` from it.
3. `helm upgrade` with the new tags. Running sessions keep their pod; new sessions get the new image.
   The warm pool refills from the new spec.

**Guards before selling** (decision 0030 §5, plan 17): outbound allowlist, budgets, audit log, abuse
check, image scans.

**Checks.** Plan 13's "Done when" on the real cluster: user B's pod shows nothing of user A; a killed pod
resumes elsewhere; two relay replicas route to the node. The meter records the right minutes
(plan 17).

**Rollback.** `helm rollback` to the previous revision; sessions in flight finish on their pods.

### 4.3 · Dedicated machines (decision 0030 §4)

**What ships.** Nothing separate: the control plane creates a Hetzner VPS per purchase, with cloud-init
installing the released harness (`CLOUD_INSTALL_URL=https://getorrery.dev/install.sh`) and joining it.

**Before launch.** Check every size in `cloud/sizes.toml` is orderable (go-live B3's walkthrough
refuses otherwise); run one real machine end to end with Stripe in test mode.

**Updates.** A machine runs the harness released on the day it was created. There is no automatic
update for instances yet: re-running the install script (or rebuilding the machine) moves it to the
latest release. An update path is open work.

## Order of a full release

1. Harness tag → `orrery-releases`, install scripts.
2. ADE: sync `vendor/orrery`, then tag → `orrery-releases`, updater.
3. Sites: changelog and docs.
4. Cloud: control plane image, then `helm upgrade` for the pool.

## Environments

| Environment | What | Where |
|---|---|---|
| Local | The whole platform on one machine | `python scripts/stack/stack.py up` (`docs/stack-walkthrough.md`) |
| Test | The compose stack with Caddy's internal CA, mail catcher | Any machine (`cloud/README.md` "A test deployment") |
| Production | `getorrery.dev`, `cloud.getorrery.dev`, `app.getorrery.dev`, the pool | Plan 16 |

## Open questions

- Where the control plane and the pool run (plan 16 questions 1 and 2).
- Windows and macOS signing at launch.
- A staging copy of production before Stripe goes live, or the test environment only.
