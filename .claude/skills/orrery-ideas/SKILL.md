---
name: orrery-ideas
description: Show the ideas and the progress of the Orrery loops in the browser. Use when the user types /orrery-ideas or asks to see the ideas, the bucket or what the loops are doing as a page.
---
1. Start the server in the background, from the root of the worktree: `node .claude/skills/orrery-ideas/view.mjs`
   If the port is taken, a page may already be running: check http://localhost:4500 first, or give another port as the argument.
2. Give the user the address it prints.

The shortlist comes first: the features that won their round and that the user has not judged yet. They are built without waiting for it. What the user keeps is
built first, and each word on them teaches the next round (`node .orrery/features.mjs taste`), so ask for these before the rest.

An idea shows its card: two lines, the problem, what is new, each screen it changes today and with it, who it touches, whether a prompt can do it and what it costs. The full text is under "For the builder".

The product of an idea says who notices it, never where the code is ("The product" in the ideator's ideas.md).
The search and the filters stay in view while you scroll, and in the address with the chosen idea: a reload or a copied link shows the same.

The review: each idea can be kept, dropped with a reason, put off, given a priority, made smaller or commented, one by one, by group or by keyboard.
Keep asks why too, and an answer is not needed: a reason teaches the next round.
Export saves only these changes, in the downloads folder: `orrery-review-….json`, and `orrery-review-private-….json` for security problems.
When the user says they exported a review, run `node .orrery/bucket.mjs review FILE [FILE]` in the ideator's folder with the newest of each, and tell them what it could not change.
It is the user's word: never write or change such a file yourself.

After a review, each idea the user wrote about is reworked and marked: `node .orrery/bucket.mjs answer ID "what changed"`. In the list it carries the tag **Answered**
(before that, "Not answered yet"), and its page says what changed next to what the user had said. The checkbox "Answered" beside the filters, or
http://localhost:4500/?answered=1, shows only these. Only the answers to the last review carry it: the next review takes it off all older ones, and they stay in the history of their idea. An idea they dropped stays dropped: it cannot be marked or edited.

Limits:
- It shows both loops and their ideas, from every worktree of this clone on this computer. A loop on another computer shows only what reached main.
- It only reads files. The user's choices stay in their browser until Export saves them as a file, and nothing changes before that file is applied.
- Only ideas nobody builds yet can be reviewed: up next, not judged, and for later.
- It shows the private security items too. Only this computer can open it: never expose it or share it.
- A reload forgets which groups were closed and which ideas were ticked, not the choices made in the review.
- It stops when the session that started it ends.
