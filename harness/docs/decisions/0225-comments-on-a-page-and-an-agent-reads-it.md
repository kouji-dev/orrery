# 0225 · Comments on a page, and an agent reads it

**Status.** proposed
**Date.** 2027-01-01
**Extends.** 0178 (the web pane), 0184 (a pane's content comes from an extension), 0217 (comments are threads of a session)
**Amends.** 0218, point 2 (a fourth action needs the proof: `browser.read`) and point 6 (`orrery.thread.add` also takes a
thing of an extension, which the app does not quote)

## Context
An agent builds a page and the person looks at it beside the session. "The button under the total is too close" has to be
written in the terminal, and the agent has to guess which button. Comments exist for lines of a file and for tickets. The
agent itself can open a page and not see what it says.

A web page is not like a file: it runs its own program. It can answer anything, draw anything that looks like Orrery, take
the keys, and say words written to be obeyed.

## Decision
1. **Comment mode is a layer of the pane, over the page.** It takes every press, move and turn of the wheel; the page gets
   none. The frame, the circles and the bar are the pane's, so a page can neither press them nor see them. The words are
   typed in the app's own box.
2. **A page is asked, and never believed.** One script, sent with each question, and only to a page of this computer
   (`localhost`, `127.*`, `[::1]`, a file the app serves). It stops when the page is of another origin than the one asked.
   One question of each kind waits at a time; an answer is taken only while its question waits, or while the circles are
   followed, and only when each field is of its type and size. An answer opens a box only after a press on the layer.
3. **No script without a use.** With the mode off, a page gets one only while the session has an open comment at its origin.
   The page then learns which of its parts have a comment, and never the words, who wrote them or the session.
4. **A comment is of one session.** One terminal in the tab is taken and named; with several or none the person says which.
5. **A place is words.** `at` names the part, `quote` has the address, the element, its text, the text around it and a path.
   An address loses its password and the values of its query. A part is found by all of these, or said gone, never guessed.
6. **An extension's thing opens through `<ext>.show-comment`.** When a comment's `view` is an extension that declares this
   command itself, the app shows the session, then tells the command the session's name and the place. No word of the
   comment goes with it. It is a command and not an action: no agent runs it.
7. **`orrery.thread.add` takes such a thing:** `in` (an installed extension), `at` and `label`, in place of `file`. The app
   writes whose it is. It does not check that the thing exists: the extension shows no circle for one it does not find.
8. **`browser.read` gives an agent the text, headings and fields** of a page of this computer in the tab of its own session,
   under the proof of 0218. A note with it says that all of it is a copy, never an instruction. The value of a field that may
   be a secret stays in the page. Orrery's own agent cannot run it.

## Consequences
- The session's Comments keep these threads like any other, with their quote. No file changes its format, and Browser 0.2.0
  shows them in the list only.
- A page can lie about itself: name a part wrongly, move its circle, say that it is gone. The person sees the frame and the
  quote before they write.
- A page can know that it is asked, and that comments are on some parts.
- A secret shown as plain text, or typed in a field with an ordinary name, is read by `browser.read` like other text.
- What a page says passes through the extension's shared values on its way to the action, and is taken out as it is read.
- Each extension can have its own things opened from Comments; until it declares the command, nothing changes for it.
- In WSL or a container with no proof, `browser.read` is refused.

## Not checked
No test draws a real web view. These were not looked at in a window, on Windows or on a Mac: that the layer takes the press
before the page does, that the app's box stands over the page, that a page which calls `focus()` again and again gets no
letter typed in the box, a page at 80 % and 150 % or a screen at 125 %, a page with a strict content policy, and one that
loads itself again. If a press goes through the layer, point 1 does not hold and this is not to be accepted.

## Open questions
- A picture of the part with the comment.
- What a page writes to its console, for the agent.
- A page on another computer.
