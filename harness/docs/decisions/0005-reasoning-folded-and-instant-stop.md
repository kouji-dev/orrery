# 0005 · Reasoning is streamed and folded by default; Esc and Ctrl+D stop at once

**Status.** accepted
**Date.** 2026-09-24
**Amends.** [0002](0002-declarative-ui-tree.md) (turn content and keys every client honours); `orrery-agui` drift list (`REASONING_*` no longer deferred)

## Context

A model's reasoning reached the kernel and the transcript and stopped there:
the host dropped `ThinkingDelta`, AG-UI's `REASONING_*` events were listed as
deferred, and no store held it. A local model that writes its reasoning
inline (`<think>…</think>`) put all of it into the answer instead — the one
place it should not be.

Stopping was uneven. Esc stopped a turn only while one client flag said a
turn was running; Ctrl+D quit the process without cancelling anything, and
the partial answer was lost; a consent bar swallowed Esc; a tool was never
told its call was cancelled, only dropped.

## Decision

1. **Reasoning is content, streamed.** The host publishes a turn's reasoning
   as AG-UI `REASONING_START`, `REASONING_MESSAGE_START`,
   `REASONING_MESSAGE_CONTENT`, `REASONING_MESSAGE_END`, `REASONING_END`.
   `REASONING_ENCRYPTED_VALUE` stays out: it is the provider's to replay, not
   the person's to read. Inline `<think>…</think>` at the start of an answer is
   reasoning, split out in the kernel for every provider alike.
2. **Folded by default.** Every client draws a turn's reasoning as one line —
   `✻ Thinking… Ns ▸` while it streams, `✻ Thought for Ns ▸` once done — and
   the text only when opened. A click on that line toggles it; Ctrl+O toggles
   the newest one. Open or folded is the client's view state, like scroll
   position: never sent to the host.
3. **Esc stops, at once.** Esc cancels whatever runs — a turn, a tool, a flow —
   in every client, whatever else is on screen; on a consent bar it denies and
   stops. The partial answer stays, marked `⨯ interrupted`.
4. > Amended by [0028](0028-quit-is-not-cancel.md): the stop is recorded as `closed`, and resume continues it.

   **Ctrl+D stops and quits.** It cancels whatever runs, gives the turn a
   moment to settle so what was produced is saved, and exits.
5. **A tool is told.** A call's cancellation reaches the tool (`CallCtx`), and
   an out-of-process tool gets `$/cancel`.

## Consequences

- `TurnView` gains `reasoning`; conformance gains `reasoning-folded`.
- The kernel emits `orrery.turn.cancelled`, which clients already read.
- A message queued during a turn that was stopped is not sent on its own.

## Open questions

- Whether a harness may declare reasoning open by default.
