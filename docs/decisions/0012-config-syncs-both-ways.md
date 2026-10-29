# 0012 · A joined machine's configuration syncs with Orrery Cloud both ways

**Status.** accepted, settled with the user on 2026-10-16; its synced sections extended by [0017](0017-profiles-sync.md)
**Date.** 2026-10-16
**Amends.** [0007](0007-providers-configured-centrally.md) §4 ("a key typed on the machine itself …
never leaves it"), superseded for joined machines; `vision.md` §4 invariant 2 (reworded below).
0007 §1–§3 and §5's first two sentences stand.

## Context

Found on the live run of plan 10 (2026-10-16): a machine set up before it joined keeps its setup to
itself, and Cloud never learns of it; a `/providers` run in a Cloud session writes the machine's own
layer, which then overrides Cloud on that machine and reaches no other machine; saving a provider in
Cloud does not make it the one sessions use (`providers.default` stays unset); nothing tells a
person with no provider what to do. The owner wants one configuration, kept in Cloud, the same on
every machine, with a conflict asked about rather than settled silently.

## Decision

1. **One configuration per account, held in Cloud,** the same on every joined machine (one's own
   computers and booked instances). The machine's file still reproduces it (harness decision 0003:
   the file is the setup).
2. **Joining compares.** `orrery node join` reads the machine's user layer (providers, keys,
   defaults, extensions) and Cloud's, and Cloud shows the result:
   - machine has setup, Cloud has none → what was found, uploaded on one confirm (items can be
     unticked); keys sealed in the vault;
   - Cloud has setup, machine has none → Cloud's is written to the machine (as today);
   - both, and they differ → one row per key, the machine's value against Cloud's (secrets masked),
     picked per row or all at once; the result then reaches every machine.
3. **After joining, a flow saves to Cloud.** `/providers` and every setup flow on a joined machine,
   Cloud's pages and the ADE's settings write Cloud's configuration; every machine has it within
   seconds (the existing hint + fetch).
4. **A hand edit is asked about.** A change typed into a joined machine's `config.toml` is seen
   within seconds and shown in Cloud ("VECTORGP66 changed `providers.default` locally") with
   **Sync to Cloud** or **Use Cloud's**. Until answered, the machine keeps its own value and Cloud
   says so (harness decision 0054).
5. **Keys leave a machine only on the person's confirm** (§2, §4), over the node's authenticated
   channel to the control plane, never through the relay (0007 §3).
6. **Picking a provider makes it the default.** The first provider saved in Cloud becomes
   `providers.default`; the agent defaults show "not set" when none is, never a placeholder.
7. **No provider is said, with the way out.** Cloud's New session, the chat's empty state and the
   ADE say a machine has no provider and open the provider setup (`/providers` in the chat).
8. **Not joined, nothing changes.** Standalone `orrery` keeps its own file, as today.
9. **Invariant 2 becomes:** *Secrets are never readable by the relay. The control plane stores them
   encrypted and hands them only to the user's own nodes. A key leaves a machine only when the
   person confirms it.*

## Consequences

- The node keeps, per delivered key, the value it was given, so a hand edit is told from a delivery
  (today it records only key names).
- Cloud gets a pending-changes store per machine (local edits awaiting an answer) and a join
  comparison.
- The harness core gains at most a generic seam to send a flow's write elsewhere; Cloud itself
  stays out of the core (harness vision, the core stays minimal).
- Plan [11](../plans/11-config-sync.md) builds it.

## Open questions

- Workspace-layer (`.orrery/config.toml` in a repo) keys: synced, or always local? [Local; reported
  as overrides, harness 0054 open question.]
- Per-extension settings and their live reload: in plan 11, the reload rule in a harness decision
  (harness 0052 open question).
