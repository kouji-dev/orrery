---
name: orrery-ideas
description: Show the ideas and the progress of the Orrery loops in the browser. Use when the user types /orrery-ideas or asks to see the ideas, the bucket or what the loops are doing as a page.
---
1. Start the server in the background, from the root of the worktree: `node .claude/skills/orrery-ideas/view.mjs`
   If the port is taken, a page may already be running: check http://localhost:4500 first, or give another port as the argument.
2. Give the user the address it prints.

Limits:
- It shows both loops and their ideas, from every worktree of this clone on this computer. A loop on another computer shows only what reached main.
- "Needs you" is what to tell the user first: big ideas that wait for a yes, runs to review, and questions in product/approvals.md.
- It only reads files. Ideas change through `node .orrery/bucket.mjs`.
- It shows the private security items too. Only this computer can open it: never expose it or share it.
- It stops when the session that started it ends.
