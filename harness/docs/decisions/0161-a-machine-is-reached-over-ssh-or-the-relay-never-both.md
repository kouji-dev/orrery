# 0161 · A machine is reached over SSH or through the relay, never both

**Status.** accepted · 2026-11-24 (the user, in session: "ssh for one directional when you don't need that
machine's agents to be available everywhere (web, mobile, ade); a machine that is relayed cannot be ssh to")
**Date.** 2026-11-24
**Amends.** decision [0146](0146-the-app-shell-tabs-layout-keys-machines.md) §5 (the ADE's machines gain the relay as
a second route, and one rule between the two)

## Context

- The ADE (`orrery --ade`) reached another machine over SSH only (decision 0146 §5). The relay carried Orrery
  sessions for `orrery attach`, the web and the phone; the ADE had no code for it.
- The person's picture: an ADE open on each machine shows every machine with its agents; or an ADE on one and
  Orrery's harness on another, both seen from the ADE.
- An agent already lives on its machine's node, not in the ADE (decision 0145): an ADE that reaches a node shows
  what it holds. A node already serves a client the relay opens "exactly as a client of its own `/ws`"
  (`orrery-relay` `link.rs`), terminals included.
- With two routes to one machine every agent would be listed twice, and nobody could say which one a key went
  through.

## Decision

1. **Two routes, one per machine.**
   - **SSH** is one direction and private to the ADE that set it up: `[machines.<name>] ssh` in `config-ade.toml`.
     For a machine whose agents need not be seen anywhere else.
   - **The relay** is for a machine whose agents are to be seen everywhere the person is signed in (every ADE, the
     web, the phone): the machine joins once (`orrery node join <relay>`), and every ADE signed in to that relay
     (`orrery login <relay>`) lists it.
2. **A joined machine is not added over SSH.** `orrery machine add` and the ADE's Add machine ask the machine
   whether it is joined to a relay; when it is, they refuse and say why and what to do (it is already listed once
   you sign in; `orrery node leave` there to use SSH instead). `--no-check` does not skip this check when the
   machine answers.
3. **A machine in both lists is shown once.** If `[machines]` names a machine that the relay also lists (it joined
   after it was added), the ADE shows the relayed one and says on its row that the SSH entry is unused, with the
   command that removes it.
4. **This computer is never reached through the relay by its own ADE.** The relay's list minus this machine.
5. **How the ADE reaches a relayed machine:** as it reaches an SSH one, with a command that carries one connection
   on stdin and stdout: `orrery node --stdio --machine <name or id>`, the harness's own client of the relay (its
   sign-in, its TLS settings, its errors). The ADE holds no token and speaks to no cloud.
6. **SSH stays the default and needs no account.** With no sign-in the ADE lists the SSH machines only and says
   nothing about the relay.
7. **The Machines screen names the route** of every row: `local`, `ssh <address>`, `relay <relay's host>`.

## Consequences

- **A relayed machine next to you still goes through the relay**: slower than SSH, and the relay can read it
  (platform decision 0008: no end-to-end encryption for now). The person who wants neither does not join it.
- **The relay needs the Cloud control plane** beside it (pairing, tokens, the list of machines). One of the person's
  own computers can run both; nothing of Orrery's has to be rented.
- **The ADE depends on the `orrery` beside it for the relay**, as it does for SSH (`ssh … orrery node --stdio`): a
  harness built without the `cloud` feature lists SSH machines only.
- **Rule 2 is checked where the machine is added.** A machine joined later is caught by rule 3, not refused.
- **The list of relayed machines is read, not pushed**: the ADE asks `orrery machines --json` when it starts, when
  the Machines screen opens and every 30 seconds while it is open. A machine that joins meanwhile shows within
  that time.
- **Not in this decision:** the ADE on macOS (plan 53); a session of Orrery's harness started by hand outside the
  node (it is not a node terminal, so no ADE lists it).
