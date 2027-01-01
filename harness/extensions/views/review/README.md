# Review

The agent's diff, a comment on any line. It runs git and writes nothing.

In an app that keeps the comments (`threads`, decision 0217) Review keeps none: it draws the session's threads between the
lines and opens the app's box, and what `review.comment` queues is moved into threads by the app. `review.add` is refused
there: an agent writes in its own name with `orrery.thread.add` (decision 0218). In an older app Review keeps its own
queue, sent to the agent's terminal as one message from **Feedback**.

## Commands it serves

Another view runs these with `run(name, args)`.

| Command | Args | Does |
|---|---|---|
| `review.comment` | `[agent, path, where, text]` | Adds a comment to that agent's queue, which the app moves into the session's threads (an older app: shown in Review's list). Deprecated: a view writes with `threads`. |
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

- Threads: the shown file is read a second time, whole (`git diff -U1000000`), only when it has a thread or a comment
  begins; over 4 MiB of diff it is not, and its threads are in the app's list only. A thread that cannot be found has no
  circle here: a line over the diff counts them, and a press on it opens the app's list. One found on a line no hunk
  holds shows only in the app's list. The pointer's place is used when a line's number is pressed: a press says no place of its own.
- The place in the diff is kept while files change, as in Changes: the change you read stays at its height when lines come or
  go above it. When the file you read changes itself, marked lines are lost, and lines added inside the change you read,
  above your line, still move it. The place is not kept per file, and an older app keeps the distance from the top only.
- A patch over 4 MB, or with too many changes for nsh's diff (its changes times its lines over 100 million: a second or two),
  is not drawn, and says why. A patch with a line over 2,000 characters has no syntax colours.

The rest is of Review's own queue, in an older app:

- Not sent until the person presses Send in Review (or OK on its card): a comment only waits in the queue.
- At most 50 comments go in one message; the rest stay queued for the next Send.
- The queue is kept on disk (the app's per-extension store, 64 KB) and comes back after a restart. A change is written
  400 ms after the last one: quitting within that loses it. A queue over 64 KB is not kept, and a notice says so.
- Served from app start, tab open or not; not while Review is not installed, is still loading, or failed to start.
- `path` is taken as given (backslashes turned to `/`); it is not checked to exist.
- A failure (unknown agent, no file, empty text) is a notification, not an answer: `run` answers before Review hears
  the command, so the caller cannot tell it failed.
- The same path, place and text twice is kept once while the first still waits; a place comment is never marked "moved", since it has no line to
  follow.
- A comment being typed stays when the agent changes its file: over the diff when its line is no longer in it, with the words
  of the line it was begun on. It is dropped when another file or folder is shown.
- A comment Review 0.1.2 or older put on a change further down a file may name another line. It is marked "moved" when no line
  of the diff has its number; else nothing tells it apart: check its line before you send it.
- Desktop: the file list is `git diff --numstat` only; a file's patch is read when it is shown and kept until the
  diff is read again (r, ↻, another folder).
- Desktop: on the Review card, "moved" shows only for files whose patch has been read; Send and Feedback read the
  commented files first, so the message is always checked.
- Desktop: the file list makes only the rows in view and recycles them as it scrolls, so 50 or 10,000 files cost the
  same. A row scrolled out loses its hover and focus; the list scrolls to the shown file when it changes other
  than by a press on its row (whether a row is in view is told from the estimated height). Every row is 28 high: a row that grew taller would be placed by the estimate.
- The terminal form still reads the whole patch at once: n/p step through the hunks of every file.
