---
name: orrery-ideas
description: Show the ideas and the progress of the Orrery loops in the browser. Use when the user types /orrery-ideas or asks to see the ideas, the bucket or what the loops are doing as a page.
---
1. Start the server in the background, from the root of the worktree: `node .claude/skills/orrery-ideas/view.mjs`
   If the port is taken, a page may already be running: check http://localhost:4500 first, or give another port as the argument.
2. Give the user the address it prints.

The shortlist comes first: the features that won their round and that the user has not judged yet. They are built without waiting for it. What the user keeps is
built first, and each word on them teaches the next round (`node .orrery/features.mjs taste`), so ask for these before the rest.

The review: each idea can be kept, dropped with a reason, put off, given a priority, made smaller or commented, one by one, by group or by keyboard.
Export saves only these changes, in the downloads folder: `orrery-review-….json`, and `orrery-review-private-….json` for security problems.
When the user says they exported a review, run `node .orrery/bucket.mjs review FILE [FILE]` in the ideator's folder with the newest of each, and tell them what it could not change.
It is the user's word: never write or change such a file yourself.

Limits:
- It shows both loops and their ideas, from every worktree of this clone on this computer. A loop on another computer shows only what reached main.
- It only reads files. The user's choices stay in their browser until Export saves them as a file, and nothing changes before that file is applied.
- Only ideas nobody builds yet can be reviewed: up next, not judged, and for later.
- It shows the private security items too. Only this computer can open it: never expose it or share it.
- It stops when the session that started it ends.
