# 0023 · The ADE joins its computer; a join happens once; a machine comes back by itself

**Status.** accepted, settled with the user on 2026-10-24
**Date.** 2026-10-24
**Amends.** [0014](0014-a-session-moves-between-machines.md) §9 (the "Move to…" control, extended
below); nothing else. Invariant 1 (nodes dial out) is kept.

## Context

Found on 2026-10-24:
- The ADE signs in to Cloud, but the node it starts on the same computer is never joined. Its
  sessions reach Cloud only after an `orrery node join` by hand.
- Approving a pairing always creates a new machine row, and `node join` never checks for an existing
  enrolment. Joining again gives duplicate machines.
- In development, three node homes exist. Only a throwaway one is joined, and nothing starts the
  node again after a restart.
- A computer that was switched off can't be started from Cloud, and a session there can only move to
  an online *instance*.

## Decision

1. **The ADE runs the join, and Cloud authorises it.** Only a process on the computer can write the
   node's key and enrolment (invariant 1).
   - On the ADE's first Cloud sign-in it asks once: **Use this computer as a machine in Cloud**.
     The answer is remembered.
   - On yes, the ADE asks Cloud for a one-time join token, using its own sign-in. It then runs
     `orrery node join --env-file` on the node home it starts, the path booked instances already
     use. There's no second device code and no browser step. The file is removed after the join.
   - In development (`ade` dev build against the dev Cloud), the answer is yes and no prompt is
     shown.
   - A no can be changed in Settings → Orrery Cloud.
2. **A machine is joined once.**
   - Cloud keys a machine by its node public key. A pairing or token join from a key already
     enrolled returns that machine, renamed when a new name is given, and issues a fresh node token.
   - `node join` with a valid enrolment for the same Cloud says so and changes nothing. `--force`
     pairs again.
3. **A joined computer starts its node at logon.** The join installs the autostart (`node up
   --install`) by default. `--no-autostart` and the ADE's join screen can turn it off. The ADE also
   starts the node whenever the ADE runs (as today).
4. **A session whose machine is offline can be continued.**
   - **Start & continue**: a booked instance that is off is powered on, and the client attaches to
     the session when it is online.
   - **Move to…**: lists every online machine of the account, own computers included, not only
     instances. It uses 0014's state machine and its rules for an offline source (the lease must
     have expired).
   - An own computer that is off is shown as "Start Orrery on \<machine\>", with the command.

## Consequences

- Cloud gains `POST /machines/join-token` (a person or a signed-in client) and machines keyed by
  public key. Older duplicates are left as they are, and the person can remove them.
- The ADE gains the join step and its Settings toggle. The dev scripts lose their own join.
- Plan [14](../plans/14-machines-sessions-live.md) builds it.

## Open questions

- Waking a sleeping computer (Wake-on-LAN through another machine on the same network): later, if
  asked for.
