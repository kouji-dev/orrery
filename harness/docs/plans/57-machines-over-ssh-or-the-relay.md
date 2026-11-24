# 57 · The ADE's machines: SSH or the relay, proved with a Linux container

**Status.** Built and proved 2026-11-24 from this computer to Linux containers set up as separate machines
(`conpty/ade_machines.py` 21 checks, `relay_docker.py --bridge` 15, `ade_ssh.py` 9). Open: a real second computer,
the Mac; see Open.
**Decision.** [0161](../decisions/0161-a-machine-is-reached-over-ssh-or-the-relay-never-both.md) (amends 0146 §5).
**Boards.** `design/ade-terminal`, the Machines screen: a `relay` row and an unused SSH entry (120 columns).

**Goal.** From this computer: the ADE reaches one Linux machine over SSH and another through the relay, each
showing its own agents, with the rule between the two enforced. Every step proved against a Linux container
standing in for the second computer; the real Mac comes after.

## Impact

- **Levels touched:** the ADE's host (`harness/clients/app/src/machines.rs`), its shell (`ui/machines.tsx`), the
  harness CLI (`orrery node --stdio`, `orrery machine add`, `orrery node leave`). No invariant moves; decision
  0146 §5 is amended.
- **UX:** the Machines screen gains rows it did not have and one word per row (`relay`); nothing else moves. First
  seen: the machines of the relay appear by themselves after `orrery login`. Loading: `◌ connecting`. Failure: the
  row says the harness's own words and the fix. Empty: no sign-in, no relay row, no message. 80 and 40 columns:
  the route's detail (the relay's host, the SSH address) is what is cut. No colour: the words `relay` and `ssh`
  carry it.
- **DX:** one command to remember per route (`orrery machine add`, `orrery node join`); a mistake (adding a joined
  machine over SSH) fails with the fix.

## Contract

- **`orrery node --stdio --machine <name or id>`**: one connection on stdin and stdout to that machine through the
  relay, one JSON message a line each way, as `orrery node --stdio` gives for this machine. It opens no session.
  Exit 0 when stdin closes. Refusals on stderr with the fix, exit non-zero: not signed in (`orrery login <relay>`),
  no such machine (`orrery machines`), the machine offline, the relay unreachable.
- **`orrery machines --json`**: `{ "machines": [{ "id", "name", "presence", "os", "active_sessions", "this"? }],
  "relay": "<relay's host>" }`; `this` is on the row of the machine this home is joined as.
- **`orrery node status --json`** gains `"joined": { "relay": "<url>", "machine": "<name>" }` when this home is
  joined; absent when not.
- **`orrery.machines` to the shell**: each machine carries `how` (`"local"`, `"ssh"`, `"relay"`), `detail` (the SSH
  address, or the relay's host) and `unused` (an SSH entry shadowed by a relayed machine, rule 3).

## How the second computer is made (so the proof means something)

A Docker container, set up as a machine somewhere else (`relay_docker.py`):
- **a network of its own** (`docker network create`), its own address and host name; no file and no loopback
  shared with this computer (checked: this computer's ports do not answer on the container's `127.0.0.1`);
- **the relay reached by name over that network** (`orrery-relay.localhost`): the name is this computer here (a
  `.localhost` name is loopback on Windows, so the two servers stay on loopback and no firewall is asked) and, in
  the container, this computer's address through Docker's gateway (`--add-host <name>:host-gateway`). Every URL the
  cloud hands out carries the name (`stack.py up --advertise`);
- **TLS on the relay**, with a certificate for that name signed by a development authority the container is told to
  trust (`[cloud] tls_ca`);
- **real SSH**: `sshd` in the container, a throwaway key, the sandbox's own SSH config (never the person's `~/.ssh`);
  its port is published on this computer's loopback only.

## Steps

### S0 · What exists, proved again
- [x] SSH against a Linux container: `conpty/ade_ssh.py`, 9 of 9.
- [x] The relay on one computer: `stack.py up`, a second home joined with `node join`, approved with the new
      `approve <code>`, `machines` lists both `online`.

### S1 · The relay with a Linux container
- [x] `conpty/relay_docker.py`: the stack on loopback (`--tls --advertise orrery-relay.localhost`), the container
      as above; it joins by device code over TLS, is approved here, runs its node.
- [x] Checks: its own address; the relay's name is another machine there; nothing of this computer on its
      loopback; `machines` lists it `online`, `os` linux, beside this computer's own node.

### S2 · The harness's side (CLI)
- [x] `orrery node --stdio --machine <m>` (`orrery-node` `cmd/cloud.rs` `stdio_to`): the bridge of the contract,
      reusing the sign-in, the machine lookup and the WebSocket client `orrery attach` uses.
- [x] `orrery machines --json`: `this` and `relay`. `orrery node status --json`: `joined`.
- [x] `orrery machine add`: refuses a joined machine (rule 2); `--no-check` skips it only when ssh cannot reach the
      machine at all.
- [x] `orrery node leave`: forgets the enrolment, stops the node and its start at login.
- [x] Proof (`relay_docker.py --bridge`, 15 of 15): a terminal opened on the container through the relay prints
      `Linux` and the container's host name; `node status` there says `joined`; an unknown machine is refused with
      the fix.

### S3 · The ADE
- [x] Host (`src/machines.rs`): a machine is a `Route` (SSH or relay) through one keeper, one `Node`, one backoff.
      The relay's machines come from `orrery machines --json` (start, Machines open, every 30 s while open), minus
      `this` (rule 4); an `online` one is dialled with the bridge command.
- [x] Rule 3: an SSH entry the relay also lists is not dialled, shown `unused` with `orrery machine remove <name>`,
      and dialled again when the relay stops listing the machine.
- [x] Shell: the route on each row and in a tab's header (`(ssh)`, `(relay)`); New agent's Where lists a relayed
      machine; `x` on a relayed row says it is the relay's; Add machine shows the refusal of a joined machine.
- [x] Boards: the Machines screen with a relay row and an unused SSH entry, at 120 columns.

### S4 · Proof, both routes at once
- [x] `conpty/ade_machines.py`, 21 of 21: this computer with the ADE, `ssh-box` over SSH, `linux-box` through the
      relay. The Machines screen lists the three with their routes, both remote ones connected; an agent started on
      each remote machine by its own node shows in the ADE as a tab whose screen says that machine's name; a tab's
      header names its route; adding the joined machine over SSH is refused with the two ways out and nothing is
      saved; an SSH entry written by hand for it is shown unused with its remove command, the machine listed once;
      `x` on the relayed row removes nothing and says whose it is.
- [x] Non-interactive: the agent on `linux-box` is started with `orrery node --stdio --machine` (`terminal.open`
      through the relay), and `relay_docker.py --bridge` reads a terminal's output the same way.

### S5 · Docs
- [x] `docs-site/use/ade.md` (Machines: the two routes, when to use which, the rule, limits), `use/cloud.md`,
      `reference/cli.md` (`node --stdio --machine`, `node leave`, the refusal), `docs/stack-walkthrough.md`
      (`--advertise`, the container tests, `--lan` with `--tls`).
- [x] Clip coverage (platform plan 20): a row; the ADE is not recordable yet.

## Found while proving it

- **The first run's panel stayed over agents found on another machine**: it opens when this computer's node holds
  no agent, the remote ones arrive after, and the panel has no `esc`. A tab arriving now closes it.
- **The stack's own node join registered a start-at-login task** on the person's account and then `up` failed on
  "a node is already running": everything `up` runs now has `ORRERY_NO_AUTOSTART=1`.
- **The first container test hid the network**: the relay was forwarded to the container's own loopback, so nothing
  proved that a separate machine reaches it by an address. It is a name over the container's network now, with TLS.
- **A test's `Hello` with a number for `protocol`** was refused by the node through the relay with the node's own
  words: the refusal itself crossed the relay, which is the bridge working.
- **Headless tests cannot press a screen's keys** (the agent's terminal keeps the focus): `x` on a relayed row is
  pressed in the real terminal (`ade_machines.py`).

## Open

- **A real second computer, the Mac**: SSH from this computer (`orrery machine add`), then the relay with
  `stack.py up --lan <address>`. Nothing here crossed a real network, a router or a firewall.
- **The ADE on the Mac itself** (so each ADE lists both): waits for the ADE's macOS build (plan 53).
- **Not built:** a one-time hint in Machines when the `orrery` beside the ADE has no relay support (it lists SSH
  machines only and says nothing); boards at 80 columns for the new rows.
- **A relayed machine named with a `/`** would break terminal ids (`<machine>/<terminal>`); names from the cloud
  are not checked for it.
- **A machine whose `orrery` is too old to say `joined`** is let through by `orrery machine add`.
- **Two ADEs on one agent** both type into its terminal; nothing shows the other is there.

## Risks

- **The relay needs the Cloud control plane**, whose work is paused: the tests start both from this checkout.
- **Docker on this computer has hung under parallel load**: one container test at a time.
- **A container proves Linux, not macOS**, and one computer proves no network, firewall or real SSH setup.
- **The list is polled**, so a machine that joins shows up to 30 seconds late.
- **The relay can read what it carries** (platform decision 0008): a relayed machine next to you still goes
  through it.
