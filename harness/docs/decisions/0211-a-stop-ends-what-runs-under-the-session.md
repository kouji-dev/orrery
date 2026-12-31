# 0211 · A Stop ends what runs under the session, and names what left it

**Status.** proposed
**Date.** 2026-12-31
**Amends.** 0145 §3 (`terminal.close` stops the process), 0187 (one more variable in every terminal)

## Context
Stop ended one process. A dev server the agent had started kept its port, and nothing said so. Programs also leave a
session on purpose: a build server others use, an editor, another node.

## Decision
1. **Living parents end.** Stop and Delete end the session's program and everything under it whose chain of parents still
   runs, which is what Performance shows. A child older than its parent is not its child: pids are used again.
2. **The marker only names.** Each terminal's programs get `ORRERY_TERMINAL_RUN`, a value never used twice. A program that
   detached itself and still carries it is named after the Stop, never ended by it.
3. **A program with a window of its own is set aside and named** (Windows). A console window is not one: what runs in it
   (`start powershell`) is under the session's program and ends with it. An `orrery node` is neither ended nor named, nor
   is what runs under it.
4. **End them** ends what was named, each found again by its pid and its start; a window is asked to close. A client
   never sends a pid: the node ends only what it named itself. Terminal ids are new at each start of a node, so a press
   that comes late is refused (`left_unknown`) and never reaches another terminal: the app says so and the button goes. For
   a machine that is only not connected it stays.
5. **No question is added before a Stop.** One line after it, for all the stops of that moment, in the footer for 8
   seconds and in the notices. After 5 seconds those that are over are told without the slowest.
6. **Only a press does this.** `terminal.close` ends the tree with `tree: true` alone, which Stop and Delete send. A
   program that ends by itself ends nothing, and so does an older app's close.

The marker does not end anything because everything a session ever started inherits it. Ending by it would take a Gradle
daemon another session uses, or an editor on Linux.

## Consequences
- The port of a detached server needs one more press.
- A server that ran on after a Stop by luck, still under its session's program, now ends with it.
- Not seen: WSL, containers, services, scheduled tasks. Not named: a program that dropped the variable.
- Linux and macOS do not say which program has a window, so one under the session's program ends with it.
- An older node ignores `tree` and names nothing. After the node starts again, or 32 later stops, End them no longer
  knows a stop.
- A node that cannot read the processes ends the program alone and says that it could not (`left: null`); the footer says
  it too. It names 50 programs at most and counts the others (`more`).
- A look at every process of the machine at each Stop. Nothing runs between two stops: no timer, no handle.
- Orrery's own agent is not a terminal and ends as before.

## Open questions
The port of a program in Performance, and ending it from there. Closing a program's window with the Stop.
