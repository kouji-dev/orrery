# 0166 · The node keeps each terminal's screen: a snapshot on attach, one stream per client, flow control

**Status.** accepted · 2026-12-05 (the user, in session: "for a terminal multiplexer this is a core feature …
streaming the terminals' output should be handled really carefully"; "we need to adopt tmux logic, and one stream
per client … unless you think of another way that will keep the performance better; make sure that all terminals
work and are efficient")
**Date.** 2026-12-05
**Amends.** decision [0145](0145-the-node-hosts-terminals.md) (what `terminal.attach` sends and how output flows).
Old clients keep working: everything new is asked for by the client.

## Context

- The node owned the terminal and relayed its bytes: the last 256 KiB again on attach, then numbered chunks to
  every attached connection. It knew nothing of the screen. Found on 2026-12-05: every attach on a connection
  started another stream (output drawn twice), a replay can start inside a sequence and has lost the modes set
  before it, a connection that falls behind skips chunks and draws a wrong screen until it attaches again, and
  nothing slows a program that floods.
- Some terminal multiplexers keep the screen in the server and send each client the state; some editors relay the bytes
  and keep a hidden emulator beside the terminal to restore the screen and to pace the program.

## Decision

1. **The node runs a terminal emulator for each terminal** and keeps its screen: the grid, the cursor, the modes
   (alternate screen, bracketed paste, mouse, cursor keys), the title, and scrollback.
2. **Attach is a snapshot.** A client that asks for it (`"v": 2`) is answered with bytes that redraw the screen as
   it is now, with its scrollback's tail, and the number of the last chunk the snapshot holds. Nothing is replayed.
3. **Live output stays the terminal's own bytes,** numbered, from the chunk after the snapshot: the fastest path,
   and the client's emulator keeps its own scrollback.
4. **One stream per client per terminal.** An attach returns a subscription (`sub`); attaching again on the same
   connection replaces it; `terminal.detach` ends it; a closed connection ends its subscriptions.
5. **Flow control.** A v2 client acknowledges what it has taken (`terminal.ack`). When what waits for a
   subscription passes a limit, the node stops queuing for it and sends a new snapshot (`terminal.resync`): a slow
   client shows the present, never a broken past. The program itself is not paused.
6. **One size.** A terminal has one size: the last client that typed in it decides (`terminal.resize` from it is
   applied; another client's is kept for when it types); every subscription is told the size
   (`terminal.size`).
8. **The terminal code is kept in separate parts, one per concern** (the pty, the screen, the log of chunks, a
   client's stream, the size rule, the state signals, the registry, the wire), each with its own tests and knowing
   nothing of the others' insides; only one place puts them together. A later change to one concern touches one
   part. Plan 60 names them. The clients keep the same split.
7. **Every kind of terminal is checked by a corpus:** recorded sessions of real programs, cut at random places,
   must give the same screen through the emulator, through a snapshot, and through a resync.

## Consequences

- The emulator is a dependency of the node (`vt100`, behind a small trait so it can be replaced): what it does
  not model (images, hyperlinks, some rare modes) is not in a snapshot; the live bytes still carry it.
- A snapshot costs memory per terminal (the grid and the scrollback kept: 2 000 lines by default).
- A client on v1 behaves as before, replay and all.
- Colours and the cursor are still drawn by each client's own terminal widget; a snapshot only makes the state it
  is fed correct.
- Not in this decision: the node redrawing each client itself (tmux's rendering), search and "read a pane" on the
  node, scrollback kept across a node restart.
