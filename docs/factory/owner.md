# What only the owner can do

In this order. Each line ends with the task it closes; `pnpm factory gate <task>` checks it. Details: [`../go-live.md`](../go-live.md).

## The harness

1. Review the working tree, then say "commit" (HAR-06).
2. Check that the npm and crates.io tokens in `~/.tauri/release.env` still work, and that crates.io's may publish a new
   crate. Look at the Codemagic minutes left (HAR-09). Then fill the first date below.
3. `pnpm release:harness release` (HAR-10), once `--dry-run` is green (HAR-07).
4. The macOS checklist on a real Mac (HAR-11). Then fill the second date.
5. Decide whether the Claude Code provider stays on the public list (HAR-04).

## Cloud, free plan

6. Move `getorrery.dev`'s name servers from Hostinger to Cloudflare. Copy every record first, mail included (CLD-04).
7. Cloudflare: a token (Tunnel edit, DNS edit on that zone) and an R2 bucket with a key for it (CLD-04).
8. Hetzner: a project for the control plane, with its token. `pnpm deploy:cloud server` makes the server (CLD-04).
9. GitHub sign-in app, a mail provider with SPF and DKIM (CLD-05).
10. Answer the `OWNER` marks in `docs/legal/` (CLD-06).
11. `pnpm deploy:cloud check`, `tunnel`, `deploy <commit>`, `status` (CLD-07).
12. Install the app on an iPhone and an Android phone, get a push, answer it (MOB-12). Then fill the third date.

## Cloud, sold machines

13. Publish the session image and make it public (CLD-10).
14. Decide prices, VAT and the unpaid-account rule; Stripe and a second Hetzner project; buy one machine in test mode (CLD-13).

## Cloud, the shared pool

15. Choose and pay for a cluster (CLD-21).

## Dates

Replace `no` with the date (`2026-12-31`).

release-tokens-checked: no
mac-tested: no
phone-tested: no
