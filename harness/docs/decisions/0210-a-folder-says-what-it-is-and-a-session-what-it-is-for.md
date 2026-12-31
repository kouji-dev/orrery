# 0210 · A folder says what it is, and a session what it is for

**Status.** proposed
**Date.** 2026-12-31
**Amends.** 0165 and 0179 §2 (a folder's row is one line)

## Context
The sidebar shows a folder's name and a number. A session's header shows its directory, and a fixed sentence while it
waits. With nine sessions the person opens each to remember what it is for. The user (2026-12-30): "The sidebar shows
folders and not what goes on in sessions."

## Decision
1. **A folder has a line:** its `description`, else the folder its sessions share, else how many folders they are in,
   else that it has no session. It is worked out from the paths as text: no disk, no git, no model.
2. **A session has a line:** the one the person wrote, else the title its agent gave its window. It is never in the
   sidebar. It is in the pane's header, the tab's tooltip, Go to, and Needs you once the session is done.
3. **A title shows only when it says something:** not for a shell, a stopped session or Orrery's own agent, and not one that is a path or
   only repeats the agent's, the session's or the folder's name. It is read when the session's state changes, so a title
   that moves all day does not move the screen.
4. **No title while the session needs the person.** The header shows `Asks:` and the question's own words, beside the person's
   line at most.
5. **One height at a time:** every row is 28 points until one folder has a description, then every row is 44.
6. **Both are config:** `[[folders]] description`, and `[layout.lines]` by the session's `id`. A key on `[[sessions]]`
   would keep an older app from starting that session (0200). A repository's file may describe its own folders, and says
   nothing of sessions.
7. The host cleans a line and refuses one over 120 characters.

## Consequences
- 17 folders fit in 800 points instead of 27, once one is described. The folders keep three rows (0191), so extensions'
  sections get 48 points less when they fill the sidebar.
- A title is the program's word: it can be wrong or out of date.
- A line edited in the file by hand shows at the next start.
- Orrery Desktop 0.30.21 names both keys and ignores them; a version before it does not start with them.
- Desktop only: folders exist nowhere else.

## Open questions
Lines an agent writes, by a call to the person's own plan. Whether 44 for every row is the right price of one description.
