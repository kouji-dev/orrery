# 0219 · A view's calls stay on its session

**Status.** proposed
**Date.** 2026-12-31
**Amends.** 0143 §2 (machine calls went to the machine of the focused agent), 0178 (its consequence "views keep following
the last focused session while a web pane has the focus" holds for the panels only)

## Context
A file open in Files is one of the session it was opened from. Its calls went to the machine of the session in front, read
when each call arrived. With sessions on two machines, a save could check the file on one and write it on the other: the
person brings another tab to the front, and an autosave or a slow read does the rest. `fs.trash`, `fs.remove`, `fs.rename`
and `fs.mkdir` read the session in front later still, after a trip through the shell.

## Decision
1. **A pane, a view's tab and a dialog are on the session they were opened on.** A pane keeps it hidden or moved. A tab
   opened again from another session moves to that one, unless its extension says that something in it is unsaved: it
   stays, and the footer says to save first. A dialog has the one in front when it opened, until it closes.
2. **`focused()` and every machine call say the same session.** The two change together: views pass `focused().cwd`, and one
   machine's folder must not run on another.
3. **The shell says each view's session, the host looks it up by the view's key.** A call names no session, so no view
   changes. A view still chooses one as it opens a pane (`openPane({ of })`: any open session's), and the pane's calls run
   there, inside that session's folder. It comes with the post that says what is in front: no trip more for a call.
4. **A call whose session is gone is refused, with what to do, and never sent elsewhere.** Gone is deleted, or on another
   machine now. A later session of the same name is not it, nor is a machine that took the name of the one it was on: the
   shell keeps the machine's address, and the relay's id for it. The end of a watch still goes through.
5. **A pane finds another session only on the same machine:** the first beside it in its tab. So unsaved text is kept by
   putting the pane beside one.
6. **Panels, the footer and the sidebar follow the session in front,** as before; with none in front, the last one that
   was. What they open is on that one. Once that one is gone, what they still show of another machine opens in a pane
   whose calls are refused, never on this computer. A folder an extension fills, and its dialog, are on none.

## Consequences
- What follows the focus keeps the gap between two calls: the Files tree's New file lists, then creates.
- Closing Changes while it discards returns its last calls to the session in front; git's folder is in each call, so
  another machine refuses or lacks it.
- The session is not saved with the tabs. A restored pane takes the first session of its tab, which is the wrong one when
  the tab holds two of two machines and the pane was the second's. Alone, it takes its folder's first, and none when the
  folder is on two machines: it says to close it and open it from a session. A restored view tab takes the session in
  front before it was first shown, else its folder's first by the same rule.
- A machine that goes from SSH to the relay, or back, reads as another one: its panes are gone, and take a session
  again only once it is back on the first route, with one of its sessions beside them. An SSH address that leads to
  another computer now is not noticed.
- `once` no longer finds a pane on another machine: a file of each machine has a Files pane of its own.
- An agent's action served by a panel or a tab is refused when the asking session is on another machine than the view's.
- Search's Replace writes through Files' tree, which follows the focus: it stops when another machine comes in front, and
  lists the files left.

## Rejected
- **Each call carries a session.** The view would choose its machine, and every view would change.
- **The view's folder decides.** Two machines have the same path.

## Open questions
- A call that is refused when the session changed since the last one, for the views that follow the focus.
