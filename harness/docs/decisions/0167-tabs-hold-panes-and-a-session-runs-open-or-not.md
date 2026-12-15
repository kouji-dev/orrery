# 0167 · Tabs hold panes, and a session runs whether it is open or not

**Status.** accepted · 2026-12-05 (the user, in session, on the boards `design/desktop/desktop.dc.html`: "every new
click on a terminal should open a separate tab"; "two to three terminals can be grouped in one tab"; "the fact
that it's not used in any of the open [tabs] doesn't mean that it's stopping"; "a stop button … a resume
session"; "a continue button"; "this session state should be only on the sidebar, not in the tabs"; "Ctrl W
closes only the focused pane"; "saving tabs, yes"; "go ahead, start implementing all those changes, and align the
UI with the design")
**Date.** 2026-12-05
**Amended by.** decision [0180](0180-an-updated-app-restarts-its-node-and-continues-its-sessions.md) (an older node is restarted by the app, and its sessions continued).
**Amended by.** decision [0179](0179-folders-are-the-top-tabs-sessions-are-tabs-under-them.md) (folders are the top bar's tabs, a folder's sessions tabs under it; every session is in a folder).
**Amended by.** decision [0177](0177-a-sessions-folder-is-a-workspace-running-or-not.md) (a stopped session keeps its views, and its folder is a workspace).
**Amended by.** decision [0178](0178-a-web-page-is-a-pane.md) (a pane shows a session or a web page).
**Amends.** decision [0164](0164-the-desktop-is-sessions-in-folders.md) (what opening, closing and removing a
session mean; where views show); [0165](0165-the-desktop-is-compact.md) (the rail's rows). Desktop only, IDE mode.

> **Amended by decision [0176](0176-imports-from-other-apps-are-sources.md):** §4. An import from cmux may write a
> `[[tabs]]` group for a workspace split into two or three panes.

## Decision

1. **Open and running are two things.** A session runs in the node whether or not a tab shows it. Closing a tab or
   a pane closes the view only. **Stop** ends its terminal and keeps the session; **Start** starts it again;
   **Continue**, for a session whose launcher can, starts it resuming the agent's last conversation; **Delete**
   removes the session (it asks, and stops it). A stopped session's pane is a placeholder (Stopped, its directory,
   Start, and Continue for an agent): its screen is gone.
2. **A press on a session opens it in its own tab** (and starts it if stopped); if it is open already, that tab
   shows. Nothing replaces what a tab holds.
3. **A tab holds one pane, or a group of two or three** in one row or one column. Groups are made by a tab or a
   sidebar session dropped on a pane's edge, by Split right / Split down, and undone by moving a pane to a new tab.
   The top-left of a pane's header is a switcher: picking a session puts it in that pane (swapping when it is shown
   elsewhere). `ctrl+w` closes the focused pane; a tab closes with its last pane.
4. **Tabs and groups are configuration:** `[[tabs]]` in the desktop's file, written as they change and restored
   at the next start.
5. **A session's state shows in the sidebar only,** by its icon: stopped (dimmed, no mark), running (a dot),
   working (a turning mark), needs you (the badge), and open in a tab (a bar on the row). The icons-only rail shows
   the same; a folder's icon the strongest of its sessions. Tabs show no state.
6. **Start and Stop are icon buttons** in the primary and the danger colours, in every pane's header, on a
   sidebar row under the pointer, in the menus and the folder popover.
7. **Files:** a changed file's name, and every folder above it, takes its git colour. One press on a changed file
   opens Changes on it (when a Changes view is there); a double press on any file opens it in a new tab: its
   content, highlighted, editable. Each pane of a group has its own view panels; a file tab is never in a group.
8. **Changes** is the dialog of the board: the changed files as that same tree (the checkbox indented with its
   level, the first level under the Staged / Unstaged checkbox), the diff on the right, icon-only switches. Tree is
   the default; `[extensions.changes] list = "flat"` (Settings) changes it.
9. **The kit's checkbox** is the quieter one of the design system, everywhere.

## Consequences

- **Working is what the node already knows** (an agent's progress signal or hook): a plain shell that prints
  shows as running, not working.
- **Continue needs the launcher's word:** a launcher with no `continue` has no Continue button.
- A stopped session keeps nothing of its screen; scrollback is lost with the terminal (decision 0166 keeps it
  only while the terminal lives).
- More than three panes in a tab, mixed rows and columns, and a file beside a terminal are not offered.
- Agent mode and Orrery's own agent as a chat session are designed later; the mode switch stays.
- Not in this decision: pinned sessions and a section of running sessions at the top of the rail.
