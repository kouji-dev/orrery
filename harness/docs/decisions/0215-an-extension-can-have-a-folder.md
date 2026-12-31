# 0215 · An extension can have a folder

**Status.** proposed
**Date.** 2026-12-31
**Amends.** 0184 §5 (what a view may ask of the desk), 0208 (the app pins a folder it makes; its question on `pinned`
is answered no)

## Context
An extension's page sits beside a session: a third of a tab, and gone from the screen with the folder. A web page or a
board the person looks at all day has no place of its own. Mail, a board and a page were weighed as a fourth kind of
thing in the sidebar and left: a folder already has a row, a tab, a pin and a number.

## Decision
1. **`[app.folder]` in a manifest** names the pane that fills a folder: `pane = "page"`, and `many = true` when there
   may be several. It is a table of its own, since an older Orrery only warns of an unknown table.
2. **A folder is of sessions or of one page.** `[[folders]] view = "browser:page"` says which. The page has the whole
   place: no strip, no header, no session beside it. It holds no session, and a session cannot be made or moved there.
3. **The app makes the first one,** pinned, when the extension is installed or turned on, and says so in the footer. A
   repository's extension gets none.
4. **The extension may make more** with `desk.openFolder`, when its manifest says `many`: behind what is in front,
   never pinned, said with **Open** and **Undo**, 12 in all.
5. **Only the person pins, closes and deletes.** A view that closes or moves its page there is refused, and no action
   of the app does it for an agent. Views are not told which folder is pinned.
6. **The only folder of an extension is turned off, not deleted:** its menu turns the whole extension off. One of
   several is deleted, with Undo.
7. **No session is lent.** The page has no folder and no machine of a session: its calls run on this computer, on what
   its `[requires]` lists.
8. **It runs from the first time it is shown** until its folder is closed.
9. **The row's number is the page's own badge.** The app draws the row; the extension draws nothing in the sidebar.

## Consequences
- Whoever has Browser gets a pinned folder after the update. Turning it off turns off its panes beside sessions too.
- Each open folder is one more copy of a view, 256 MB at most. A hidden page may play sound.
- An update of the extension, or a switch between light and dark, loads the page again from its saved state.
- While a repository's file sets the list of folders, no extension's folder shows and none can be made.
- A hand-made row can put sessions in such a folder: they move to `home`, and the footer says how many.
- Orrery Desktop 0.30.21 ignores `view`: it shows the folder with the page as a tab, and may put sessions there. A
  version before it does not start with the key.
- Desktop only: folders exist nowhere else.

## Open questions
A folder on another machine. An agent that opens one for the person's yes. A page with a session beside it.
