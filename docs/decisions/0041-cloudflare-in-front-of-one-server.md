# 0041 · Cloudflare in front of one server; customers' machines stay on Hetzner

**Status.** accepted · 2026-12-24 (the user, in session: "use Cloudflare for deploying … the cloud app", and "manage the
deployments of VPS for people either through Cloudflare or" Hetzner); the split below is how the build carries that out
**Date.** 2026-12-24
**Amends.** decision [0027](0027-repositories-and-builds.md) §2 (the Cloud image is pushed to ghcr.io, as a private package);
decision [0029](0029-getorrery-dev-three-hosts.md) (the domain's DNS moves to Cloudflare). Answers open question 1 of plan
[16](../plans/16-cloud-deployment.md)

## Context

- The control plane is one container with a database file, the relay beside it, and a backup job
  (`cloud/docker-compose.yml`). The relay holds a WebSocket per machine for days.
- Cloudflare Containers were read against that (their documentation, December 2026): the disk is empty after every
  restart, a host restarts them without warning, and a long WebSocket into a container is not described. Cloudflare sells
  no server that stays up with a disk.
- Machines for customers are already made, billed and destroyed through Hetzner's API (`cloud/server/src/provider.rs`).

## Decision

1. **Cloudflare is the front:** DNS, certificates, the tunnel and the off-site backups (R2). The server opens no web port.
2. **One small server is the back.** It runs the compose files as they are, with `docker-compose.cloudflare.yml` on top.
3. **Customers' machines stay on Hetzner.** The control plane's own server lives in another Hetzner project, with another
   token, so nothing the product does can delete it.
4. **One command deploys:** `pnpm deploy:cloud`. It takes an image by its commit, never `latest`, backs up first, tests the
   public address, and goes back to the image before when that fails. The image is a private ghcr.io package.

## Consequences

- Moving to another host is the same command against another address: nothing in the product knows Cloudflare.
- Self-hosting without Cloudflare is unchanged: `cloud/docker-compose.yml` alone, with its own certificate.
- The site stays on Render.

**Limits.**
- One server: a deploy or a reboot is a pause of seconds, and a dead server is down until it is rebuilt from a backup.
- Cloudflare ends TLS, so it can read the traffic, as decision [0008](0008-sign-in-network-relay.md) already says of the relay.
- Cloudflare drops a WebSocket when it updates its own network. Nodes and clients reconnect by themselves.
- An older image does not undo a database migration. The backup made just before the deploy is the way back.
- A backup is a day old at worst.

## Open questions

- None.
