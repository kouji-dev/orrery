# 0022 · A joined machine's configuration syncs automatically; joining is the confirm

**Status.** accepted, settled with the user on 2026-10-24
**Date.** 2026-10-24
**Amends.** [0012](0012-config-syncs-both-ways.md) §2 (a join import or conflict shown for a
pick) and §4 (a hand edit asked about), superseded; [0017](0017-profiles-sync.md) §1 ("a hand edit
asked about"); `vision.md` §4 invariant 2 (reworded below). 0012 §1, §3, §5–§8 stand; 0017 §2
stands (a profile's `env` still syncs as references only).

## Context

0012 asks the person about every key a joined machine holds that Cloud does not hold the same: at
join, one row per key, and after a hand edit, **Sync to Cloud** or **Use Cloud's**. The owner wants a
change made anywhere, in Cloud or on any machine, to reach everything on its own, with no rows to
answer. They also want a machine that comes back after a while to bring its changes with it when it
joins or attaches again.

## Decision

1. **Last write wins, everywhere.** A change to a synced key (0012 and 0017's sections), made in
   Cloud, by a flow, or by a hand edit of a joined machine's `config.toml`, becomes the account's
   value and reaches every joined machine within seconds. Nothing waits for an answer.
2. **The order is Cloud's.** Cloud applies the writes in the order it receives them. A machine that
   was offline sends its changes when it next connects, and they count as written then. A key
   removed by hand is removed from Cloud too.
3. **Joining is the confirm.** Accepting a join (`orrery node join`, the device code page, or the
   ADE's "Use this computer", decision [0023](0023-the-ade-joins-its-computer.md)) is the person's
   one consent to send this machine's configuration, keys included, to Cloud. The join screen says
   so. Keys go sealed into the vault over the node's authenticated channel, never through the relay
   (0007 §3).
4. **At join, the machine's keys are uploaded.** A key Cloud does not have is added. A key both
   hold with different values takes the machine's value, since joining is its write. Cloud lists
   what changed, so the person can see it and undo it.
5. **Every write is audited and undoable.** Cloud keeps who wrote each key, from which machine or
   page, and when, with the previous value (secrets masked). The machine page and Agent defaults
   show it with **Restore**.
6. **The machine layer stays.** A key the person set for one machine only stays that machine's. An
   automatic upload writes the layer the key already lives in, else the account layer.
7. **Invariant 2 becomes:** *Secrets are never readable by the relay. The control plane stores them
   encrypted and hands them only to the user's own nodes. A key leaves a machine only for a Cloud
   the person joined that machine to; joining is the consent.*

## Consequences

- The node uploads a local change as soon as it sees one (the 2 s look, harness 0054). The
  `answers` round trip of plan 11 is used only for the join's first upload.
- Cloud web drops the per-key **Sync to Cloud** / **Use Cloud's** rows. The history with
  **Restore** replaces them.
- Harness decisions 0054 and 0055 still tell a hand edit from a delivery and a flow. The origin is
  now recorded in the history and no longer gates the upload.
- Plan [14](../plans/14-machines-sessions-live.md) builds it.

## Open questions

- Workspace-layer keys stay local (0012's open question, unchanged).
