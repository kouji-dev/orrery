# Go live: the owner's runbook

The ordered steps that turn the 12 🟡 rows of [`release-readiness.md`](release-readiness.md) into ✅.
Every step needs an account, a decision or a run only the owner can make. Each step says what you need,
what to do, what to set in `cloud/.env` on the server, the check that proves it, and the row it moves.
Placeholders: `<your-domain>` (the hosted cloud; the `/next/` landing assumes `cloud.orrery.kouji.dev`),
`<server>` (the VPS), `C="docker compose -f cloud/docker-compose.yml"` on the server.

**Order.** The steps are numbered by area, but run them in this order: A1–A3 → B1, B2 → C1 → D3 (0.24.10, then the merge) →
C2–C5 → B3 → B4 → B5 → D1, D2 → B4 live → D4 → E. The [day-one path](#day-one-go-live) is the shortest subset.

## A · Infrastructure

**A1 · Domain and DNS.** Need: a domain you control and a Linux VPS (Docker + Compose v2, 2 vCPU / 4 GB is plenty).
- DNS: `A` (and `AAAA` if the VPS has IPv6) record `<your-domain>` → the server's address. Optional `CAA 0 issue "letsencrypt.org"`.
- Firewall on the server (and the provider's): inbound 80/tcp, 443/tcp, 443/udp only.
- Check: `dig +short <your-domain>` prints the server's address.

**A2 · Compose up with a real certificate.** Need: A1; repo access on the server (the repo is private: a deploy key or `gh auth login`).
```bash
git clone https://github.com/kouji-dev/orrery && cd orrery
cp cloud/.env.example cloud/.env
openssl rand -base64 32   # → CLOUD_MASTER_KEY  (store a copy in a password manager, off this server)
openssl rand -base64 32   # → RELAY_TOKEN
openssl rand -hex 32      # → CLOUD_METRICS_TOKEN
```
`cloud/.env`: `CLOUD_DOMAIN=<your-domain>`, `CLOUD_MASTER_KEY`, `RELAY_TOKEN`, `CLOUD_METRICS_TOKEN`,
`CLOUD_INSTALL_URL=https://orrery.kouji.dev/install.sh` (explicit, the default), leave `CLOUD_TLS` unset (`acme`).
Compose derives `CLOUD_BASE_URL`, `CLOUD_RELAY_URL` and the relay's `RELAY_PUBLIC_CLOUD_URL` from the domain.
Until C4 publishes `ghcr.io/kouji-dev/orrery-cloud`, build on the server:
```bash
$C up -d --build --wait
```
Check (all must hold):
```bash
curl -sv https://<your-domain>/readyz 2>&1 | grep -E 'issuer|"ok"'   # issuer: Let's Encrypt; {"ok":true,"database":"ok"}
curl -s https://<your-domain>/relay/info                              # {"cloud_url":"https://<your-domain>",…}
curl -s -H "Authorization: Bearer $CLOUD_METRICS_TOKEN" https://<your-domain>/metrics | head -3
$C ps                                                                 # cloud, relay healthy
orrery login https://<your-domain>/relay && orrery node join https://<your-domain>/relay && orrery machines
```
Then `orrery attach <machine>/<session> -p "hi"` exits 0. Moves: Blockers "TLS behind a real certificate" (closed).

**A3 · Backup schedule.** The `backup` service already backs up at start and daily (14 days kept, `cloud/backups`).
Add the off-machine copy, same 14-day rotation (privacy text §4–§5), e.g. root's crontab:
```cron
30 4 * * * rsync -a --delete /srv/orrery/cloud/backups/ <offsite-host>:orrery-backups/
```
Check: `$C restart backup && $C logs --tail 1 backup` → `backup: /backups/orrery-cloud-<UTC>.db`;
`$C exec -T backup sqlite3 /backups/orrery-cloud-<UTC>.db "pragma integrity_check"` → `ok`; the file appears off-site next day.
Restore runbook: `cloud/README.md` "Backups" (drilled). Moves no row (Operations row is ✅); required before selling.

## B · Accounts

**B1 · GitHub OAuth app.** Need: a GitHub account or org that owns the app.
- github.com → Settings → Developer settings → OAuth Apps → New OAuth App (org: Organization settings → Developer settings).
- Homepage URL `https://<your-domain>`; **Authorization callback URL `https://<your-domain>/api/v1/auth/github/callback`** (exact).
- Generate a client secret. `cloud/.env`: `GITHUB_CLIENT_ID=…`, `GITHUB_CLIENT_SECRET=…` (leave `GITHUB_OAUTH_BASE`/`GITHUB_API_BASE` unset). `$C up -d cloud`.
- Check in a browser: sign-in → GitHub → consent → lands on `/` signed in; sign out and in again → same account (Settings shows the same email);
  an account first made by magic link with the same verified primary email is linked, not duplicated; "Cancel" on GitHub's page → `/sign-in?error=github_denied` with a message.
- Moves: **Sign-in: GitHub OAuth, magic link** → ✅.

**B2 · SMTP for magic links.** Need: a transactional mail provider and a sender address on your domain.
- Add the provider's SPF/DKIM (and DMARC) records to DNS.
- `cloud/.env`: `SMTP_URL=smtps://<user>:<pass>@<smtp-host>` (465) or `smtp://<user>:<pass>@<smtp-host>:587?tls=required`
  (URL-encode special characters in the password), `SMTP_FROM=Orrery <login@<your-domain>>`. `$C up -d cloud`.
- Check: magic link to an outside mailbox (e.g. Gmail) arrives within a minute, not in spam, headers show `dkim=pass`;
  the link opens a "Sign in" page and its button signs in **that** browser; `$C logs cloud | grep -i smtp` shows the host only.
- Moves: **Real SMTP sender for magic links** → ✅.

**B3 · Hetzner, then one real instance.** Need: a Hetzner Cloud project, a read/write API token; C2, C3 done (cloud-init installs the
published harness and pulls the universal image); a machine with this repo, Python and the Rust toolchain; stripe-mock
(`--stripe-mock <stripe-mock.exe>`, or Docker runs its image) — billing stays a mock here, B4 is the real Stripe's run.
1. Two public HTTPS names routed to the stack on that machine (the VM must reach both; loopback and private addresses are refused),
   e.g. two Cloudflare quick tunnels, one per port: `cloudflared tunnel --url http://127.0.0.1:8787` (cloud) and `… :8790` (relay).
2. One command brings the stack up, one runs every check. `HETZNER_TOKEN` is read from the environment only, never printed:
   ```bash
   export HETZNER_TOKEN=…        # PowerShell: $env:HETZNER_TOKEN = "…"
   python scripts/stack/stack.py up --real-hetzner --dir .stack-hz --public-url https://<cloud-name> --public-relay-url wss://<relay-name>
   gh gist create --public harness/clients/conformance/streams/text-turn.jsonl    # the session's repo → <gist-url>.git
   python scripts/stack/walkthrough.py instance --real-hetzner --dir .stack-hz --repo-url https://gist.github.com/<id>.git \
     --stripe-mock <stripe-mock.exe> --yes-spend          # --size cx23 --region fsn1 are the defaults
   python scripts/stack/stack.py down --dir .stack-hz
   ```
   `up` refuses unless both URLs are public and answer as this stack's cloud and relay. The walkthrough then refuses unless the size's
   `server_type` is orderable in the region (`GET /v1/server_types` + `/v1/datacenters`: it exists, is not deprecated, is in a
   datacenter's `available` list; otherwise it prints the orderable alternatives — copy `cloud/sizes.toml`, change `server_type`
   and `provider_cents`, `up` again with `--cloud-env CLOUD_SIZES=<file>`, size names stay `cx23`/`cx33`/`cx43`); it prints the
   cost (two servers one after the other, about two server-hours) and creates nothing without `--yes-spend`.
   Checks, as the fake path's: card → `creating → installing → joining → ready` (≤ 25 min); the server's type, region and its firewall with
   **no inbound rule** read from the Hetzner API; `orrery machines` online; a secret `apiKey` masked and delivered to the node;
   a session from the repo on the universal image, its fixture turn through the relay (`attach --json`), the secret in no log;
   power off → `off` + offline, on → `ready` + online by itself; destroy → server **and** firewall 404; account closure with a second
   instance ready → closed, its server and firewall 404, `/me` 401. Pass: `0 failure(s)`.
3. Cleanup is automatic: every server and firewall is labelled `orrery-walkthrough=<run id>` as soon as it exists, and the end of
   the run (pass, fail or Ctrl-C) deletes everything with that label and checks nothing is left. If the process itself died:
   ```bash
   python scripts/stack/walkthrough.py instance --real-hetzner --dir .stack-hz --cleanup <run id>   # printed at the start as RUN
   ```
   Hetzner console → Servers and Firewalls, filter `orrery-walkthrough`: empty.
4. Then production: `cloud/.env` `HETZNER_TOKEN=…` (optional `HETZNER_FIREWALL_ID`; `HETZNER_API_BASE` unset), `CLOUD_SIZES` if step 2 changed
   a type, `$C up -d cloud` (the server refuses `HETZNER_TOKEN` without Stripe: after B4 test mode).
- Rehearse the guards without a token first: `stack.py up --real-hetzner --dry-run --public-url https://example.com --dir .stack-dry`,
  `walkthrough.py instance --real-hetzner --dry-run --yes-spend --dir .stack-dry` (fake Hetzner, stops before the boot).
- Moves: **Real Hetzner calls tested against the API** → ✅ (and Blockers "Hetzner untested" closed).

**B4 · Stripe: test mode, webhook, prices, then live.** Need: a Stripe account (live mode needs D1's entity, address, VAT).
1. Test mode (Dashboard toggle): Developers → API keys → `sk_test_…` → `STRIPE_SECRET_KEY`.
2. One product, three monthly EUR prices at the totals in `docs/pricing.md` (Product catalogue → Add product, or the Stripe CLI):
   ```bash
   stripe products create --name "Orrery Cloud instance"
   stripe prices create --product prod_… --currency eur --unit-amount 999  -d "recurring[interval]=month"   # cx23
   stripe prices create --product prod_… --currency eur --unit-amount 1499 -d "recurring[interval]=month"   # cx33
   stripe prices create --product prod_… --currency eur --unit-amount 2549 -d "recurring[interval]=month"   # cx43
   ```
   `STRIPE_PRICES=cx23=price_…,cx33=price_…,cx43=price_…` (or `STRIPE_PRODUCT=prod_…` for inline prices from the size table).
3. Developers → Webhooks → Add endpoint `https://<your-domain>/api/v1/billing/stripe/webhook`, events `payment_method.attached`,
   `customer.subscription.deleted`, `invoice.payment_failed`, `invoice.paid` → signing secret → `STRIPE_WEBHOOK_SECRET=whsec_…`. `$C up -d cloud`.
4. Check: new instance without a card → "card required"; Settings → add card `4242 4242 4242 4242` → back on `/settings?card=added`, card shown;
   webhook page: `payment_method.attached` delivered 200; create an instance → one subscription in the Dashboard, first invoice prorated to the 1st;
   web app Billing shows the line, total and next invoice date; destroy → subscription cancelled, final invoice credits unused days;
   a card `4000 0000 0000 0341` (attaches, charges fail) → instance creation refused, no server created;
   optional: a test clock advanced past the 1st with a failing card → `invoice.payment_failed` → account `past_due` in Billing, `invoice.paid` clears it.
5. Live: activate the account (D1 answers), repeat 2–3 in live mode, swap `sk_live_…`, the live price ids and the live `whsec_…`; one real purchase + destroy.
- Moves: **Real Stripe** and **Billing: line items, total, next invoice** → ✅ (after the test-mode run; live is the go-live switch).

**B5 · VAPID keys and the push on a phone.** Need: A2; a phone (Android Chrome, or iOS 16.4+ with the app added to the Home Screen).
```bash
$C run --rm cloud vapid-keys     # prints VAPID_PRIVATE_KEY=… and the public key
```
`cloud/.env`: `VAPID_PRIVATE_KEY=…`, `VAPID_SUBJECT=mailto:<ops address>`; `CLOUD_PUSH_ENDPOINT_ALLOW` stays unset (FCM, Apple, Mozilla, WNS are built in). `$C up -d cloud`.
- `curl https://<your-domain>/api/v1/push/vapid` → `{"public_key":"…"}`.
- Phone: open `https://<your-domain>`, install (Add to Home Screen), sign in, allow notifications (Settings → notifications on).
- Let a session wait for you with nobody attached (e.g. `permissions.shell = "ask"` and a prompt that runs a command; close every client).
- Pass: the phone shows the "needs you" notification; tapping it opens the session's consent sheet; answering it resumes the turn.
- Moves: **Real Web Push** and **Push subscription + "needs you" notification received on a phone** → ✅.

## C · CI

**C1 · Unpark GitHub Actions.** The quota blocks every workflow. GitHub → Settings → Billing and plans → raise the Actions spending limit
(or wait for the monthly reset). `gh workflow list --all` → enable anything disabled (`gh workflow enable <name>`). Secrets present:
`gh secret list` shows `RELEASES_TOKEN` (write to `kouji-dev/orrery-releases`) and `RENDER_API_KEY`. Check: `gh run list -L 5` shows new runs succeeding.

**C2 · Harness release.** Need: C1; on `main` after D3's merge, clean tree.
```bash
pnpm release:harness release --dry-run     # prints the next version (orrery-relay is 0.1.0 → 0.2.0)
pnpm release:harness release               # stamps orrery-cli + orrery-relay, commits, tags harness-vX.Y.Z, pushes
```
(A pipeline rehearsal first: `--no-push`, push the tag, `gh workflow run harness-release.yml -f tag=harness-vX.Y.Z -f publish=false`.)
Check: `gh run watch` green; `gh release view harness-vX.Y.Z -R kouji-dev/orrery-releases` lists the four archives, `SHA256SUMS`, `harness-latest.json`;
`curl -s https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/harness-latest.json` names vX.Y.Z; on a clean Linux box
`curl -fsSL https://orrery.kouji.dev/install.sh | sh && orrery --version --json`; same on a Mac if you have one (closes the macOS caveat).
Moves: **Release: `harness-v*` builds …** → ✅.

**C3 · Universal image.** `gh workflow run universal-image.yml -f tag=$(date +%Y.%m)` (it also runs on a `main` push touching `cloud/image/**`).
Then GitHub → Packages → `orrery-universal` → Package settings → visibility **Public** (instances pull it anonymously).
Check: from a machine not logged in to ghcr, `docker pull ghcr.io/kouji-dev/orrery-universal:latest` succeeds.
Moves: **Dockerfile lints; CI builds and pushes `ghcr.io/kouji-dev/orrery-universal`** → ✅.

**C4 · Relay and cloud images.** The harness tag (C2) runs `relay.yml` and pushes `ghcr.io/kouji-dev/orrery-relay:<version>`;
the merge to `main` runs `cloud.yml` → `ghcr.io/kouji-dev/orrery-cloud:latest`. Make both packages public or `docker login ghcr.io` on the server.
Switch the server from `--build` to pulling: `$C pull && $C up -d --wait`, then A2's checks again.

**C5 · Landing deploy.** A `main` push touching `landing/**` runs `deploy-landing.yml` (or `gh workflow run deploy-landing.yml`).
Check: `curl -fsSL https://orrery.kouji.dev/install.sh | head -5` is the current script. `CLOUD_INSTALL_URL` (A2) already points there:
the next instance (B3) installs the published harness.

## D · Decisions

**D1 · Pricing and legal (14 questions).** Answer in `docs/pricing.md` §5 and the `[OWNER: …]` marks, then remove each file's DRAFT header
(the cloud's `/legal/*` banner disappears with it). Grouped as 14:
- [ ] 1 Sizes and fees (€4/€6/€9) or a margin rule · [ ] 2 Prices ex/inc VAT; Stripe Tax / reverse charge
- [ ] 3 Destroy: credit to balance, refund to card, or no proration (also refunds.md) · [ ] 4 `past_due`: days to power-off, then destroy; dunning schedule
- [ ] 5 Bill through power-off or absorb · [ ] 6 Team seats · [ ] 7 Fixed display rates or per-currency Stripe prices
- [ ] 8 Trial / credit / refund window (refunds.md hours, payout of credits)
- [ ] 9 Legal entity, address, company and VAT numbers, support/legal email, effective dates
- [ ] 10 Licence of the CLI/ADE · [ ] 11 Minimum age (18 or 16) · [ ] 12 Notice periods and any uptime commitment
- [ ] 13 Liability cap, governing law and courts · [ ] 14 Processors and retention: Stripe entity and transfer basis, SMTP provider and location, invoice and log retention, DPO, lead authority
Also fix `docs/limits.md` §1/§2 (old cx22 prices). Check: `grep -rn "OWNER\|DRAFT" docs/pricing.md docs/legal/` prints nothing; `/legal/terms` shows no banner.
Moves: **Pricing and sizes confirmed; Terms, privacy, refund text** → ✅.

**D2 · Landing `/next/` → `/`.** Review `landing/next/` (entry 143's open choices: no web fonts, draft price chip, placeholder screenshot,
legal links to `https://cloud.orrery.kouji.dev/legal/*` → `<your-domain>`, no repo link). Then move `next/index.html` + `next/img/` over `index.html`,
drop `noindex`, run `node scripts/landing/gen-sitemap.mjs`, keep `install.sh`/`install.ps1`/`changelog.html` at their URLs; replace the price chip with D1's prices.
Check: `cd landing && node check-next.mjs --online` OK (adjusted to `/`) with the legal links now requested; after C5, the live site shows it.
Moves: **Landing page reworked to the platform** → ✅.

**D3 · 0.24.10 bridge, then the merge.** Order agreed: 0.24.10 (already on `main`) is released first, then this branch is merged.
In the main checkout on `main`: `pnpm release:patch` (= `cd ade && node scripts/release/bump.mjs patch`) → tag `v0.24.10` → `release.yml`.
Then `git merge -m "merge feat/harness_claude-0917" feat/harness_claude-0917` — a merge commit, **never squash** — and push.
Check: `gh release view v0.24.10 -R kouji-dev/orrery-releases`; `git log --merges -1` on `main`.

**D4 · ADE 0.25.0.** Only after 0.24.10 adoption and your go-ahead: the gate, rehearsal and steps in
[`scripts/release/RELEASE-0.25.0.md`](../scripts/release/RELEASE-0.25.0.md) (`node ade/scripts/download-stats.mjs`, then `pnpm -C ade release`).
Check: its step 5 (stub log `relaunch target …\orrery-ade.exe`). Moves: **Release 0.25.0 with the binary rename** → ✅.

## E · Docker Desktop and the compose-level drills (optional)

Restart Docker Desktop yourself (agents may not stop processes under Program Files), `docker info` answers.
Then once, in compose form, the drills that ran on host binaries (entry 169): upgrade, `RELAY_TOKEN` rotation, backup → restore,
per `docs/operations.md` §4–§6; and `walkthrough.py instance` on Docker (`stack.py up --fake-cloud`, default boot), not re-run since entry 167.
Pass: each command's check in `operations.md`; the walkthrough prints `0 failure(s)`. Moves: Blockers "Docker engine down" closed; no 🟡 row.

## Day-one go-live

The smallest set that makes hosted paid instances sellable:
1. A1, A2, A3 — domain, compose with a public certificate, off-site backups.
2. B1 or B2 — one sign-in route (both is better; magic links need B2).
3. C1, D3, C2, C3, C5 — Actions, 0.24.10 + merge, harness release, public universal image, landing serving `install.sh`.
4. B4 test mode → B3 one real instance end to end → D1 answered → B4 live with one real purchase + destroy.
Deferrable: B5 (push), C4 (build on the server meanwhile), D2 (the old landing still serves `install.sh`), D4, E.
