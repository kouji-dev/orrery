# 60 · The node keeps each terminal's screen (decision 0166)

**Status.** Started 2026-12-05. B built: 11 recorded sessions in `orrery-node/tests/corpus` (no `more`, no curses:
vim, less and pi's start screen instead; `claude` not recorded), every check passing against the node's screen
except two gaps listed in `tests/corpus/gaps.rs`: a snapshot taken inside an escape sequence, and a UTF-8
character cut across two chunks.

## The contract every step builds against (additive to `orrery-proto` `terminal.rs`)

| Message | Direction | Fields | Meaning |
|---|---|---|---|
| `terminal.attach` | request | `terminal`, `v: 2` | Reply `{ terminal, sub, seq, state, size: {cols, rows}, snapshot }`: `snapshot` is base64 bytes that redraw the screen and its scrollback tail on a cleared terminal; `seq` is the last chunk it holds. Without `v` (or `v: 1`): today's reply and replay frame, unchanged. |
| `terminal.output` | frame | `terminal`, `sub`, `seq`, `data` | To that subscription only; `seq` rises by one from the snapshot's. |
| `terminal.ack` | post (no reply) | `sub`, `seq` | The client has taken everything up to `seq`. |
| `terminal.resync` | frame | `terminal`, `sub`, `seq`, `size`, `snapshot` | The node dropped what waited for this subscription: clear and draw the snapshot, go on from `seq`. |
| `terminal.detach` | request | `sub` | Ends the subscription. |
| `terminal.size` | frame | `terminal`, `cols`, `rows` | The terminal's size changed (another client decided). |

Limits: a subscription may have 1 MiB waiting unacknowledged before a resync; scrollback kept: 2 000 lines;
a snapshot's scrollback tail: 500 lines.

## The parts, kept apart (the person: "keep each part separate so that later enhancements don't touch every aspect")

The node's terminal code is a folder, `orrery-node/src/terminal/`, one module per concern. A module knows its own
concern and nothing of the wire or of the others' insides; `terminal/mod.rs` is the only place that puts them
together. A change to one concern is a change to one module and its tests.

| Module | Its one concern | Knows nothing of |
|---|---|---|
| `pty` | A program in a pseudo-terminal: spawn, read, write, resize, exit. | Screens, clients, the wire. |
| `screen` | What is on the screen: feed bytes, resize, snapshot. Pure: no I/O, no clock. The emulator (`vt100`) hides behind its trait. | The pty, clients, the wire. |
| `log` | The numbered chunks and the bytes kept for v1 replay. | Who reads them. |
| `stream` | A client's subscription: its queue, what it acknowledged, when it is resynced. The limits live here. | The pty, how a screen is made (it asks `screen` for a snapshot). |
| `size` | Which client decides the size. | Everything but subscription ids. |
| `signals` | Reading a terminal's state from its output and hooks (bell, OSC 9, 9;4, 777; decision 0151). | Streams and screens. |
| `registry` | The terminals the node holds: ids, names, lifetime. | Protocol frames. |
| `wire` | Protocol messages to and from the above: the only module that names `orrery-proto` terminal types. v1 and v2 are two adapters here. | How anything is done. |

Rules: no module reaches into another's fields; they meet through small traits or plain functions with domain
types (`ChunkSeq`, `SubId`, `TerminalSize`), not JSON; each has its own unit tests that need no pty (only `pty`
and `registry` tests start a process). The client side keeps the same split: `attach` (subscription, acks,
resync), `colours` (`sgr.ts`), `caret`, `keys` (input encoding), each its own file with its own tests; the
drawing component only wires them.

## Steps

- [ ] **A · the node:** the emulator behind a trait (`vt100`), fed by every chunk; the snapshot; subscriptions
  (replace on re-attach, end on detach or a closed connection); acknowledgements and the resync; the size rule;
  v1 untouched; unit tests.
- [x] **B · the corpus:** a recorder over ConPTY and recorded sessions (PowerShell 7 and 5 with PSReadLine and
  its predictions, cmd, Git Bash, a pager, a full-screen program, a resize in the middle, a flood, wide and
  combining characters, colours of every form); the checks: random cuts through the emulator, snapshot then
  continue, resync then continue, each equal to the straight run, screen for screen.
- [ ] **C · the clients:** the app's host and shell attach with `v: 2`, draw the snapshot, acknowledge, take a
  resync, detach when a terminal leaves, follow `terminal.size`; the app-side patch for doubled output goes; the
  terminal ADE's client the same; other machines (`machines.rs`) the same.
- [ ] The real window: reattach after a reload, a flood with typing, two clients on one session at two sizes,
  full-screen programs; numbers before and after. Docs: `automate/wire.md`, `use/desktop.md` Limits.

## Risks

- `vt100` may not model something a program relies on: the corpus says what, and the trait lets it be replaced.
- A snapshot larger than a frame should carry: capped by the scrollback tail.
- Two clients of different sizes: the smaller one sees a cut screen until it types.
