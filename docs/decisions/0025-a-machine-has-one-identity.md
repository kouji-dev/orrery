# 0025 · A machine has one identity: a Cloud id, proven by its node key, checked by its host

**Status.** accepted, settled with the user on 2026-10-24
**Date.** 2026-10-24
**Amends.** [0023](0023-the-ade-joins-its-computer.md) §2 ("Cloud keys a machine by its node public
key"), which is extended below.

## Context

As of 2026-10-24, Cloud gives a machine a random id on every join. It stores the node's public key
with no uniqueness rule (`cloud/server/src/routes/pair.rs`, `routes/instances.rs` `join`).
- A rejoin creates a duplicate.
- A reinstall orphans the machine's sessions.
- A home copied to another computer, or a cloned VM, runs as one machine from two places. That
  means two writers on one lease.
- An instance that is rebuilt joins as a new machine.

## Decision

1. **Three parts.**
   - **Machine id**: assigned by Cloud at the first join, stable, never reused. Kept in Cloud's row
     and the node's `cloud.json`.
   - **Node key**: the ed25519 key in `<home>/.orrery/node/node.key`. It proves the node is that
     machine.
   - **Host fingerprint**: a hash of the OS machine id (Windows `MachineGuid`, Linux
     `/etc/machine-id`, macOS platform UUID) and the node home's path, salted per account. The raw
     id never leaves the computer. It is sent at join and on each heartbeat.
2. **One machine per node home.** Two homes on one computer are two machines. The second is named
   with a suffix (`VECTORGP66 (dev)` for the ADE dev build's `.dev/orrery-home`). They never share
   sessions or a lease.
3. **How a join resolves:**
   - Same key: the same machine, with a new node token (0023 §2).
   - New key, same fingerprint (a reinstall, or a wiped home): "This looks like \<machine\>: take
     it over?". On yes, it is the same machine, its sessions kept, and the old key is revoked. Dev
     builds take it over without asking.
   - Same key, different fingerprint (a copied home, a cloned VM): while the first is online, the
     second connection is refused with "this key is in use on another computer; `orrery node join
     --force` here makes it a new machine". While the first is offline, the person is asked which
     computer keeps the machine.
4. **An instance's machine is bound to its instance.** A rebuild or re-provision of the same
   instance keeps the machine id and swaps the key. The universal image and the cloud-init user data
   never contain a node key, and they regenerate `/etc/machine-id` on first boot.
5. **A pod is not a machine.** Pooled pods (0015) run under their cluster node's `Runner`, and
   carry no machine identity.

## Consequences

- Cloud: a unique `(account_id, public_key)`, `machines.fingerprint`, and `machines.instance_id`
  for instances. Existing duplicates are left for the person to remove.
- Node: computes and sends the fingerprint, and handles the take-over and refusal answers.
- The relay refuses a second live connection for one machine id.
- Plan [14](../plans/14-machines-sessions-live.md) step 1 builds it.

## Open questions

- Merging existing duplicate rows (their sessions) into one machine: by hand for now.
