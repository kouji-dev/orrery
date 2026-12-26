# 0164 · The desktop is a terminal multiplexer: sessions in folders, agents optional

**Status.** accepted · 2026-12-05 (the user, in session: "we will pivot the product into multiplexing terminals
instead of agents. Agents will become just optional"; "a project is a folder … a folder is just a group of
sessions, and each session can have any directory"; "the left sidebar of managing the files will disappear";
"I'm talking about Orrery desktop"; on the board: "those requirements are good enough … start implementing")
**Date.** 2026-12-05
**Amended by.** decision [0179](0179-folders-are-the-top-tabs-sessions-are-tabs-under-them.md) (folders are the top bar's tabs, a folder's sessions tabs under it; every session is in a folder).
**Amends.** decision [0163](0163-the-desktop-client.md) (what the desktop's shell shows);
[0146](0146-the-app-shell-tabs-layout-keys-machines.md) (`config-ade.toml` gains keys, and the desktop ignores
`[layout] left`); [0140](0140-one-product-the-agent-workspace.md) §"agents in tabs" for the desktop only. The
terminal ADE (`orrery --ade`) is unchanged.

## Context

- The desktop's rail invented projects from directories and listed agents. Every agent tab is already a terminal
  the node runs; the node already keeps terminals alive with the window closed.
- The person wants the desktop to manage terminals first (as terminal multiplexers do), with an agent as one program that
  may run in one. The board is `design/desktop/desktop.dc.html` (`ds-ade-prototype model="sessions"`).

## Decision

1. **The unit is a session: a terminal.** It runs a shell, or an agent's CLI through its launcher. Which one is
   the person's choice when the session is made (**Run**); a shell is the default.
2. **The rail lists folders and sessions.** A folder is a name and an order: a group of sessions, no directory.
   A session may be in no folder; those are listed first. Sessions and folders are the person's: new, rename,
   edit, move (menu or drag), reorder, close; folders fold, and deleting one leaves its sessions in no folder.
3. **New always opens the dialog** (rail `+`, the bottom button, a folder's "New session here", the empty state):
   name, folder, directory, branch or a new worktree when the directory is a repository, what runs (a shell or an
   agent; model and effort for an agent). **Edit session** is the same dialog; a new directory or program applies
   when the session restarts. The one fast path is the caret's "Shell in ~".
4. **A session's directory defaults to the home folder** ("your terminal's default").
5. **Shells are configured:** `[[shells]]` (name, command, args) and `[terminal] shell` (the default's name), in
   Settings › Terminals and by hand. With none, the system's shell runs (as the Terminal dock chose it).
6. **Views plug into a session, not into the window.** A view's button sits in the pane's header when the view
   applies to that session; pressing it opens the view on the right inside the pane, one at a time; each pane of a
   split has its own. A view says when it applies with `shows` on its `[surface.<name>]`: `always` (default),
   `repository` (the session's directory is in a git repository), `agent` (an agent runs in it). A view is told
   the session's directory, branch and what runs. The desktop ignores `[layout] left`; Files and Projects no longer
   sit left of the rail.
7. **Changes is a dialog** over the window (the popup), never a stacked panel; a changed file pressed in Files
   opens it on that file.
8. **Closing the window stops nothing**; the dialog says how many sessions keep running. Opening it again shows
   the same folders and sessions; one whose terminal is gone shows as not running and starts again when opened
   (an agent with its CLI's session id, as a saved agent did).
9. **It is configuration:** `[[folders]]` (name) and `[[sessions]]` (name, folder, dir, branch, run, shell,
   session, machine) in `config-ade.toml`. The first desktop start with neither imports `[[projects]]` as folders
   and `[[agents]]` as sessions, once.

## Consequences

- **An agent typed into a shell is not seen as an agent:** only a session made with an agent in **Run** shows the
  agent's chip, `agent` views and "needs you". Detecting the foreground program is a later step.
- **Views follow the session's directory as configured**, not the shell's current directory after a `cd`.
- **The terminal ADE keeps `[[projects]]` and `[[agents]]`**; after the import the two lists no longer mirror
  each other.
- **Close removes the session** (its terminal stops); nothing stays to reopen. Only a session whose terminal died
  by itself (a restart of the node or the machine) stays as not running.
- **A plain shell does not come back with its screen** after the node restarts: it starts again in its directory.
- **Not in this decision:** ports and any program's notifications in the rail (drawn on the board, marked not
  built), free layouts beyond one split, a CLI to drive sessions, scrollback search.
- Agent mode and IDE mode both stay; IDE mode loses its left views column.
- Orrery's own agent stays a kind of session (**Run**: Orrery), drawn as its conversation.
