# A machine that comes back: its sessions go on, or say they stopped

Item: `Fmy5s2lzgr5`. The first part, ids made new at each start of a node, was built with run 25. This run is the rest.

## For the review: look here first

- `restore` in `harness/clients/app/ui/machines.tsx`: what happens to each tab when its machine is back.
- By hand, with a machine you can restart: open two sessions there, restart it. Both show as stopped, the bottom line
  names them, **Start** opens them again. Cut the network for a moment instead: nothing changes.

**To take it out:** revert the commit. Nothing on disk has another shape.

## Problem

Someone runs agents on another machine. It restarts, or its Orrery does. The app comes back to it and its tabs have to
show what is there now: the same terminal, or none. Done means: a tab only ever shows the terminal it was opened on, a
session whose terminal is gone says stopped and can be started, and a short cut of the network changes nothing.

## Options

| | Solves it | Simple | Total |
|---|---|---|---|
| **Compare the id and when it started, at the reconnect** | 5 | 4 | **9** |
| An id of the node's run with every request | 5 | 1 | 6: every request changes, and an older app would not send it |
| Mark the tab as ended, keep it | 3 | 4 | 7: Start closes ended tabs by id |

## Design

- **Node:** `terminal.open` answers `started`, as `terminal.list` does.
- **Window:** `sameTerminal` (id and `started`, not known is no). Same: attach again. Else the tab leaves, and nothing
  is asked to close. What the list has and no tab shows is added a moment later, so a tab dropped with that id is gone
  first. Only tabs that were there when the list was asked can leave. A list that is no list changes nothing.
- **An older node** does not say `started` when it opens: its list is asked once, after the open.
- **Words:** only for saved sessions that ran and are not back under their name, three by name, then a count.
- **The host** forgets a machine's streams when it has a new link: their numbers belonged to the last one.
- **The Send question** knows its tab by its state, not its id: a tab dropped while it is open is gone for it too.
- **The Machines screen** reads the list too, and can hear "connected" before the event: both go through `heard`.

## Targets

One more request for each reconnect (as before), none while connected; nothing that polls.

## Left out

- **"Not connected" in a session's header while its machine is away:** a change to the header of its own, in the bucket.
- The list before the state says connected: until the list answers (a round trip), an old tab still has its id. Older
  nodes only: on a new one that id names nothing.

## Limits

- A machine whose clock starts again with it, on an older Orrery: an equal id with an equal start, to the millisecond,
  is taken for the same terminal.
- This computer's own node is not touched here: the app replaces it itself, and drops its tabs first.

## Tried for real (2026-12-31)

A Linux container as the other machine, reached over SSH, with the released Orrery 0.6.1 there (an older node):

| What was done | What was seen |
|---|---|
| The link cut for a few seconds | the same terminal goes on, and takes keys |
| The machine restarted | both sessions read stopped; the one in front stays in front |
| The machine restarted, and another terminal took the id | alpha says it stopped; what was typed went nowhere; Start opens alpha in a terminal of its own |

Also found there: after its clock was corrected by 5 s, that machine no longer knew its own running node. An older bug of
its own, in the bucket (`Fmyb5k0tsqbse`).

**Review by an agent that did not write it:** three serious points and five small ones. Fixed: the Send question knew its
tab by the id only; another machine's start time was compared with this computer's clock; the front moved to the next
session when the last tab left (also after Stop); the notice named terminals that are no saved session. Left: a rename
made while the machine was away shows at the next start of the app, and the Stop question goes by the tab's place.

If the list itself fails after a reconnect, the app says so and the tabs stay as they were until the next reconnect.

**All suites:** 1,792 tests pass, none fails (app 416, desktop 872, node 194, command line 8, the window's own 302).

Not tried: the relay's route (the same code from the connection on), a Mac.
