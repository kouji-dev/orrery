# 0138 · The host bounds what an extension can make it hold

**Status.** accepted · 2026-11-13 (the user, in session: asked for every item of the 2026-11-12 audit to be fixed and
its decision written; this is item 94, with the process part of items 101 and 102)
**Date.** 2026-11-13
**Amends.** decision [0066](0066-every-extension-is-a-process.md) (how the host talks to an extension's
process); decision [0131](0131-memory-does-not-grow-with-time.md) (one more thing that does not grow).

## Context

Read in harness 0.4.0 ([the audit](../audits/2026-11-12/threads-and-async.md)): the host read a line from an
extension with no limit, queued model events and answers on channels with no bound (a comment said "unbounded on
purpose"), and read the next HTTP chunk before the last one was taken. A slow or wrong extension could make the host
hold as much as it sent. Each extension also got a console host of its own on Windows, and the host ran one worker
thread per core.

## Decision

1. **A line read from an extension has a cap**: 8 KB for a header, the body limit for a body. A line past it is
   refused and the extension is ended, with the error naming the cap.
2. **Queues toward and from an extension are bounded.** Model events: 256; answers and ping replies: 1,024. A full
   queue makes the sender wait; it never drops. A queue ends when its peer closes.
3. **A streamed HTTP body is read at the reader's pace**: the next chunk waits for room.
4. **The SDK sends a provider's events paced**, so a provider that produces faster than the host reads waits too.
5. **An extension's process starts with no console of its own on Windows**, and the host runs four worker threads
   (a client: two), whatever the machine.

## Consequences

- Measured on the same 20-core machine: the host holds 10 to 22 threads where 0.4.0 held 32 to 37; a run starts
  one console host where it started four.
- An extension that floods the host slows itself down. One that never reads stops being sent to.
- Drawbacks: a queue that is full for long is a stalled turn, not a growing process, and nothing reports it yet; an
  extension that starts a console program by itself, outside the broker, opens a window; four workers is a guess
  for a machine with many sessions under `serve`.

## Open questions

- A visible sign when a queue has been full for long.
- The worker count under `serve` with many sessions: not measured.
