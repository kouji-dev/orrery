# 0177 · A session's folder is a workspace, running or not

**Status.** accepted · 2026-12-10 (asked: "every plugin should be able to execute on a session regardless if the
agent is running", with the manifest's permissions as they are)
**Date.** 2026-12-10
**Amended by.** decision [0180](0180-an-updated-app-restarts-its-node-and-continues-its-sessions.md) (an older node is restarted by the app, and its sessions continued).
**Amends.** decision [0167](0167-tabs-hold-panes-and-a-session-runs-open-or-not.md) (a stopped session keeps its
views); decision [0175](0175-three-more-old-ade-features-are-left-out.md) (a file opened in the system's app comes
back, in Changes' row menu).

## Context

- A view was told of the focused *terminal*. A stopped session has none, so Changes said "Open a session", or
  showed the files of the last session that ran.
- The node took `"workspace"` (a view's `[requires] read` / `write`) to mean every session's workspace and every
  terminal's folder. A stopped session's folder was neither, so Files could not list it.

## Decision

1. **Every view follows the session shown in the focused pane, running or stopped.** The shell tells views of a
   stopped session as it tells them of a running one (its name, folder, machine, `state = "exited"`). Nothing is
   started to show a view.
2. **A session's folder is a workspace whether anything runs in it.** A client sends its node
   `sessions.folders { from, folders }`: the folders of the sessions it holds on that machine, the whole list each
   time (it replaces what `from` sent before). The node counts them with the terminals' folders.
3. **The manifest and the consent do not change.** An extension declares `read = ["workspace"]` as before; no new
   permission, no new question. A client that can open a terminal in a folder could already make it a workspace.
4. **What needs a running agent still says so:** sending a prompt or a comment to a session, and anything typed
   into its terminal, refuse a stopped session with "start it".
5. **Changes' row menu opens a file in the system's app** (`run("open", [path])`), on this computer only.

## Consequences

- An extension granted `workspace` reads (and, if granted, writes) the folder of a session that is stopped.
- The list is held in the node's memory: a node restarted under a running app has none until the sessions or a
  machine's state change, or the app starts again.
- A node older than this refuses `sessions.folders`; the app carries on, and stopped sessions there behave as before.
- A path that is not absolute is left out and counted in the answer (`skipped`).
- Not checked in the real window yet, and not on a remote machine.
