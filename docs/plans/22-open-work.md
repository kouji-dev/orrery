# 22 · Open work before each product ships

The open tasks of the former task list and of the 2026-11-07 code audit, moved here when those files were removed
([plan 21](21-the-repository-goes-public.md)). The full text of each (cause, files, fix, proof) is in this repository's history:
`git show b809a5a8:docs/factory/tasks.json` and `git show b809a5a8:TODO.md`.

**Before you rely on it:** no task was re-proved after commit `b809a5a8`, which built part of them (Cloud deploy, audit log, unpaid
accounts, monthly images, rollback, smoke checks). Check the code first, and tick what is done.

**Bold** blocks its stage. "Owner" needs an account, a payment, a choice or a phone. Each task keeps its number.

## Work

### The harness

- [x] **HAR-01** rustfmt fails on cluster.rs, so the release gate stops at its fmt step.
- [ ] **HAR-02** The test gate was red on the last attempt and has not been rerun.
- [ ] **HAR-03** Release notes are a raw commit dump and would not tell a harness user what broke.
- [ ] HAR-04 Owner: Decide whether the Claude Code provider stays publicly listed.
- [ ] HAR-05 Provider docs say claude-code is on no list, but it is listed publicly.
- [ ] **HAR-07** Pass the full release dry run: the later gate steps have not run on this code.
- [ ] HAR-08 Prove the first run of the release build on Windows and Linux.
- [ ] **HAR-10** Owner: Release harness 0.6.0.
- [ ] HAR-11 Owner: Run the Mac checklist on a real Apple silicon Mac.

### Releases

- [ ] REL-05 No single command checks a release after it is public.
- [ ] REL-06 No rollback command for the harness, Desktop or the site.
- [ ] REL-07 The site's changelog feed is still written by hand on each Desktop release.
- [ ] REL-08 Some site changes on main never deploy.
- [ ] REL-16 The deployment docs describe pipelines that no longer run.

### The phone

- [ ] **MOB-01** The web app's production build cannot resolve lexical and @lexical/*.
- [ ] MOB-02 Charts in a session fail in the browser: echarts is left as a bare import.
- [ ] **MOB-03** A session open for more than 90 s dies on the first dropped connection.
- [ ] **MOB-04** Email sign-in cannot complete inside the installed iPhone app.
- [ ] MOB-05 Signing in drops the rest of the link: the pairing code and ?review=1 are lost.
- [ ] MOB-06 Push stays on after sign-out, and shows 'On' when the server can no longer deliver.
- [ ] MOB-07 The service worker saves an error page as the offline app.
- [ ] MOB-08 Nobody is told how to install it on an iPhone, and no docs page covers the phone.
- [ ] MOB-09 Docs promise a relayed machine's Desktop agents on the phone; the web app only opens Orrery's own sessions.
- [ ] MOB-10 No gate builds or tests the web app, which is how MOB-01 went unnoticed.
- [ ] MOB-11 Stale phone documents and board labels.
- [ ] **MOB-12** Owner: Host it over HTTPS with push keys, then prove it on a real iPhone and a real Android phone.

### Cloud, free: the web app, the API, the relay, a person's own machines

- [ ] **CLD-01** Prove the control plane and its image still build and pass at HEAD.
- [ ] **CLD-02** Deploy the control plane with one command, behind Cloudflare, with off-site backups.
- [ ] CLD-03 The go-live runbook describes a flow that no longer exists.
- [ ] **CLD-04** Owner: getorrery.dev on Cloudflare DNS, and one server.
- [ ] **CLD-05** Owner: Sign-in, mail and push accounts do not exist for the hosted domain.
- [ ] **CLD-06** Owner: Terms, privacy and refund texts are drafts with blank legal fields.
- [ ] **CLD-07** Owner: First production deploy and one real machine through the relay.
- [ ] CLD-22 The self-hosted relay's systemd unit points at a file the installer no longer writes.
- [ ] **REL-09** Cloud still installs machines from the old domain.
- [ ] REL-17 The Cloud landing page at cloud.getorrery.dev does not exist.

### Cloud, sold machines

- [ ] **CLD-08** A booked instance cannot run sessions: the released archive carries no extensions.
- [ ] **CLD-09** The instance rehearsal calls Hetzner endpoints that were due for removal.
- [ ] **CLD-10** Owner: The universal session image is not published.
- [ ] **CLD-11** An unpaid instance keeps running and we keep paying for it.
- [ ] CLD-12 No way to update the harness on a sold instance.
- [ ] **CLD-13** Owner: Prices, tax and unpaid-account rules are not decided; Stripe and Hetzner accounts are untried.
- [ ] **CLD-14** Outbound allowlist is recorded but not enforced.
- [ ] **CLD-15** No stored audit log of runs.
- [ ] **CLD-16** Images are not scanned or rebuilt monthly.
- [ ] **REL-11** The image workflows cannot publish what the cluster and self-hosters pull.
- [ ] **REL-12** Owner: No Orrery image exists on ghcr.io.

### Cloud, the shared pool

- [ ] **CLD-17** The pool has no accounts: a cluster node belongs to one person.
- [ ] **CLD-18** No agent-time meter, no plans, no usage billing.
- [ ] **CLD-19** No account budget and no abuse check.
- [ ] **CLD-21** Owner: No cluster exists.
- [ ] REL-14 A Helm rollback would not bring back the old images.

### Findings of the 2026-11-07 audit, still open

Cloud (15 to 37) stays closed to the public until these are fixed. **They are readable in the history by anyone.**

- [ ] **A-15** Anyone can run Cloud out of memory without signing in.
- [ ] A-21 No disk limit per Cloud account.
- [ ] A-22 Large bodies hold the shared database slot.
- [ ] A-23 Secrets pushed from a node are stored in clear.
- [ ] A-24 A node can take over another machine's session once its lease expires.
- [ ] A-25 A node token is issued without proof of the private key.
- [ ] A-26 The push endpoint allow-list can be bypassed.
- [ ] A-27 Revoked tokens keep their event stream.
- [ ] A-28 Tables and bundles that only grow.
- [ ] A-29 Push subscriptions are uncapped.
- [ ] A-30 Closing an account can orphan a server.
- [ ] A-31 Sign-in shows SMTP errors to anonymous callers.
- [ ] A-32 Session pods can reach the cluster and private network.
- [ ] A-33 Every new instance runs `curl | sh` as root from the old domain.
- [ ] A-34 A power race brings back a destroyed instance.
- [ ] A-35 A lost lease leaves a server that can't join.
- [ ] A-36 Billing and job tables grow forever.
- [ ] A-37 The shown price can drift from the charged price.
- [ ] A-54 Workflow steps ignore the flow's cap and its phases.
- [ ] A-55 Reports and steers are lost when a run stops early.
- [ ] A-59 Structures that only grow in a long session.
- [x] A-61 An MCP OAuth token can reach the wrong resource.

## Not carried over

HAR-06 (done), HAR-09 and REL-02 (local releases, replaced by plan 21, Phase 3).

## Depends on

- Plan 21 for every release step. [Plan 16](16-cloud-deployment.md) for where Cloud runs.

## Done when

- Every bold line of a stage is ticked, with the command that proves it named in the commit. Only then does that stage ship.
