# Review

The agent's diff a hunk (or a line) at a time, a comment on each, and the comments sent to the agent's terminal as
one message. It runs git and writes nothing.

## Commands it serves

Another view runs these with `run(name, args)`.

| Command | Args | Does |
|---|---|---|
| `review.comment` | `[agent, path, where, text]` | Adds a comment to that agent's queue: shown in Review's list, sent with the others. |
| `review.discard` | `[agent]` | Drops that agent's queued comments. |

`review.comment`'s args:

- `agent`: the session's id (its terminal id), as `review.discard` takes it.
- `path`: the file, relative to the session's folder.
- `where`: a short label of the place, `line 12` or `lines 12-14`; empty for the whole file.
- `text`: the comment.

The agent reads it as `docs/readme.md` then `- line 12: <text>`, grouped with the other comments on that file.

```ts
await run("review.comment", [agent.id, "docs/readme.md", "line 12", "Say why this step is needed."]);
```

## Limits

- Not sent until the person presses Send in Review (or OK on its card): a comment only waits in the queue.
- At most 50 comments go in one message; the rest stay queued for the next Send.
- The queue is kept on disk (the app's per-extension store, 64 KB) and comes back after a restart. A change is written
  400 ms after the last one: quitting within that loses it. A queue over 64 KB is not kept, and a notice says so.
- Served from app start, tab open or not; not while Review is not installed, is still loading, or failed to start.
- `path` is taken as given (backslashes turned to `/`); it is not checked to exist.
- A failure (unknown agent, no file, empty text) is a notification, not an answer: `run` answers before Review hears
  the command, so the caller cannot tell it failed.
- The same path, place and text twice is kept once; a place comment is never marked "moved", since it has no line to
  follow.
- Desktop: the file list is `git diff --numstat` only; a file's patch is read when it is shown and kept until the
  diff is read again (r, ↻, another folder). A huge patch is read and drawn whole: there is no limit.
- Desktop: on the Review card, "moved" shows only for files whose patch has been read; Send and Feedback read the
  commented files first, so the message is always checked.
- Desktop: the file list makes only the rows in view and recycles them as it scrolls, so 50 or 10,000 files cost the
  same. A row scrolled out loses its hover and focus; the list scrolls to the shown file when it changes other
  than by a press on its row (whether a row is in view is told from the estimated height). Every row is 28 high: a row that grew taller would be placed by the estimate.
- The terminal form still reads the whole patch at once: n/p step through the hunks of every file.
