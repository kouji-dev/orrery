# 0029 · The domain is getorrery.dev: the site, the Cloud landing and the Cloud app on three hosts

**Status.** accepted, settled with the user on 2026-10-31
**Date.** 2026-10-31
**Amends.** [0020](0020-two-products-two-sites.md) §1 (the site's address) and §2 (the Cloud page and the
web app's address); its open question "a separate domain for Orrery Cloud". `landing/install.sh`,
`landing/install.ps1`, `CLOUD_INSTALL_URL`, `render.yaml` and the site links follow.

## Context

- The sites live at `orrery.kouji.dev`, the Cloud page at `orrery.kouji.dev/cloud/` and the web app is
  planned at `cloud.orrery.kouji.dev` (decision 0020).
- The owner bought `getorrery.dev` (Hostinger, October 2026) for the product.
- `.dev` is HSTS-preloaded: every host on it is HTTPS only.

## Decision

1. **Three hosts on getorrery.dev.**

   | Host | Serves | Built from | Hosted on |
   |---|---|---|---|
   | `getorrery.dev` | The Orrery site: home, `/docs/`, `/extensions/`, `/changelog`, `install.sh`, `install.ps1` | `landing/`, `docs-site/` | Render static site |
   | `cloud.getorrery.dev` | The Cloud landing (decision 0021) | `landing/cloud/` | Render static site, same build |
   | `app.getorrery.dev` | The Cloud web app, its API and the relay (`/relay`), and the phone PWA | `cloud/` | The Cloud deployment (plan 16) |

2. **The sites and the app deploy separately.** A site change never redeploys the app, and an app
   release never rebuilds the sites.
3. **`orrery.kouji.dev` redirects** to `getorrery.dev` (301, path kept) so existing install commands
   and links keep working.
4. **The install commands become** `curl -fsSL https://getorrery.dev/install.sh | sh` and
   `irm https://getorrery.dev/install.ps1 | iex`.

## Consequences

- Plan 16 moves DNS, the Render custom domains, the install scripts, `CLOUD_INSTALL_URL`,
  `CLOUD_DOMAIN=app.getorrery.dev` and every link in `landing/` and `docs-site/`.
- The GitHub OAuth callback is `https://app.getorrery.dev/api/v1/auth/github/callback`; the Stripe
  webhook is `https://app.getorrery.dev/api/v1/billing/stripe/webhook`.
- Mail for magic links is sent from `getorrery.dev` (SPF, DKIM, DMARC on that domain).

## Open questions

- Keep `orrery.kouji.dev` redirecting forever, or drop it after a year?
