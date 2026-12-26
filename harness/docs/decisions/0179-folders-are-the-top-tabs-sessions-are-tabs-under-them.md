# 0179 · Folders are the top bar's tabs, and a folder's sessions are tabs under it

**Status.** accepted · 2026-12-10 (the user, in session: "at the first level there's the folder and under each
folder there is multiple tabs, in each tab is a session"; "tabs first, those are the open folders; the second
level is the open sessions for that folder"; "restore the focus or keep opening the folders and the sessions
under them the same way they were before closing the desktop app"; "on the left side we have only folders"; on
the board `proposal-folder-tabs`: "perfect, can we implement it? but also manage the migrations")
**Date.** 2026-12-10
**Amends.** decision [0164](0164-the-desktop-is-sessions-in-folders.md) (a session may be in no folder; the
sidebar lists sessions); [0167](0167-tabs-hold-panes-and-a-session-runs-open-or-not.md) §2, §4, §5 (where a
session opens, what is saved, where a session's state shows); [0165](0165-the-desktop-is-compact.md) (the rail's
rows). Desktop only.

## Context

- The sidebar listed every session under its folder, and the top bar held one flat row of tabs. With many
  sessions the sidebar was long, and the tabs of unrelated work sat side by side.
- Some terminal apps work the other way: a workspace on the left, its terminals as tabs.

## Decision

1. **Two levels.** The top bar's tabs are the open folders. A strip under it holds the tabs of the folder in
   front: a session, a group of two or three panes, a file, a web page, a view.
2. **The sidebar lists folders only:** name, the number of its sessions, the strongest state among them. A press
   shows the folder (and opens its tab in the top bar when it was closed).
3. **Every session is in a folder.** A session with none, or naming a folder that is gone, is put in a folder
   named `home`, made first when missing. The app does this when it reads or writes the file.
4. **A tab is under the folder of its first session;** a file's tab under the folder of the session it was opened
   from. A tab that says neither (a view's, a web page alone) keeps the folder it was opened in (`[[tabs]] folder`).
5. **Closing a folder's tab** takes it out of the top bar only: the folder, its sessions and its tabs stay
   (`[[folders]] open = false`). Closing a session's tab closes the view, as before; the session keeps running.
6. **A session that is not open** is reached from the strip's list of the folder's other sessions, from a pane's
   switcher and from Go to.
7. **Restored at the next start:** the open folders, the folder in front (`[[folders]] shown = true`), each
   folder's tabs and the one it last showed (`[[tabs]] shown = true`, one per folder).
8. **A session's state shows on its tab** (stopped, running, working, needs you); a folder shows the strongest of
   its sessions on its row and its tab.
9. **What the sidebar's session row offered moves to the session's tab:** Start, Stop, Continue, Rename,
   Edit session, Move to folder, Delete.
10. **Imports** (the old ADE, cmux) put a session that had no folder in `home`.

## Consequences

- One more row: a terminal loses 28 px of height.
- The sidebar no longer shows a session's branch, ports or unread mark; a session's directory and branch are in
  its pane's header.
- A group of panes is under the folder of its first session, whatever the others' folders.
- `home` cannot be emptied by deleting it while sessions would land in it: it is made again.
- A file written by this version, read by an older one: `open`, `shown` on a folder and `folder` on a tab are
  unknown keys there, and several `[[tabs]]` rows say `shown`.
- A session in a workspace's own `config-ade.toml` that names no folder is not rewritten: it shows under the
  first folder.
- Not in this decision: dragging a tab onto a folder to move its session; a folder's tabs in a second window.
