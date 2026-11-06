# 0120 · Compaction: a person's tool with a prompt, and a checkpoint that rebuilds the top

**Status.** accepted · 2026-11-06 (the user, in session; built by [plan 49](../plans/49-the-context-the-model-is-sent.md))
**Date.** 2026-11-06
**Amends.** [decision 0080](0080-context-compaction-and-memory-defaults-and-overrides.md) §5 and §6; the plan type in
`orrery-kernel/src/context.rs`. Built on [decision 0115](0115-context-core-default-override.md).

## Context

- **The user, 2026-11-06:** compaction is an abstracted part anyone can replace. It is a tool a person can trigger, it
  takes a prompt, and from that it can rebuild part of the system prompt, the top level included. That is the dynamic
  part of the prompt.
- **Before this:** `compactor = "<name>"` exists and the model has `context.compact`. A person has no command. A
  compactor answers a summary only. The top is untouched.
- **Recorded from v0.3.2:**
  - compaction runs only when the next call would not fit;
  - the summariser gets the view after rows were dropped, so one file read never reached it (`compact_once` passes
    `draft.messages()`; `compact_on_request` already passes the whole view);
  - the summariser's prompt differs from the session's, so it misses the cache.
- **Boards:** `H2-Context-21-compact` and `H2-Context-17-ctxmeter` draw the marker, a notice at 90%, compaction at 95%
  and `/compact 8`. The drawing exists in the cells. No host sends them.
- **Claude's newest models:** keeping recent turns after a summary while resending their reasoning returns a 400 on
  accounts created from 2026-08-31.

## Decision

### 1. The part stays replaceable

`compactor = "<name>"` replaces it. Everything below is what Orrery's default does, and §4 is open to an override.

### 2. Who can trigger it

| Who | How |
|---|---|
| A person | `/compact [N] [prompt]`, in every client |
| A script | `orrery session compact <id> [--keep N] [--prompt <text>]` |
| The model | `context.compact {upto?, focus?, instructions?}`, as today |
| Orrery | At `compaction.at` of the window, 95% by default, or when the next call would not fit |

- A bare number keeps that many recent turns word for word. Everything else is the prompt.
- A person's `/compact` during a turn waits for the turn to end. Esc takes it back.

### 3. The prompt

- **It steers the summary,** as `instructions` does today.
- **From a person or an extension, it also goes in the top,** as a `focus` section until the next checkpoint. For
  example: `/compact keep the webhook retry; from now on touch only src/webhooks`.
- **From the model, it reaches the summary only.** A tool result must not be able to write itself into `system`
  by asking the model to compact.

### 4. A checkpoint rebuilds the top

In this order, first answer wins:

1. A compactor's reply may carry `top`: sections, as in decision 0115 §5. Its reply is now `{summary, usage?, top?}`.
2. A builder's `top`, with `reason: "checkpoint"`, the prompt as `focus`, and the `summary`.
3. Orrery's default: read the instruction files again, rebuild the skill index and the tool offer, and add `focus`.

A compaction inside a turn replaces the log at once; the top is rebuilt when that turn ends (decision 0115 §2.6).

### 5. What the compactor is given

The whole view since the last checkpoint, nothing dropped. The default summariser cuts each tool result to 2,000
characters for its own request, so a request that overflowed can be summarised. A named compactor gets the same
messages, uncut.

### 6. What follows a checkpoint

The summary stays a message: it can hold text from tool results, so it never goes in `system`. After it, by default:

- the lists of files read and files changed, as paths;
- the skills used since the last checkpoint (decision 0117 §5);
- the schemas of the tools used since the last checkpoint (decision 0118 §4).

File contents are not attached again.

### 7. Reasoning

Reasoning from before the checkpoint is not sent again. Inside a turn, where a round is in flight, the provider
asks the API to drop what no longer holds (`prefix_mismatch_behavior: "drop_block"` on Claude).

### 8. What a person sees

The boards as they stand, plus who compacted and with what prompt, what the top kept, and which compactor ran.
A failure leaves the history unchanged and says what to do. The meter and the notice follow `compaction.at`.

## Consequences

- **`orrery-kernel`:** `compact_once` passes the whole view; `Compacted` gains `top`; `CompactRequest` gains `keep`; a
  threshold check before each pass; the rebuild at the next turn boundary.
- **`orrery-cli`:** the `/compact` command and `orrery session compact`.
- **`wire.rs`, `context-api.json`, both SDKs:** `compactor/compact` may answer `top`.
- **Every client:** the marker, in ratatui, Ink and `@getorrery/chat`.
- **Costs and drawbacks:**
  - a compaction is one model call on the whole history at full price, since its prompt differs from the session's.
    Binding `[roles] summariser` to a cheap model is the person's way to lower it; Haiku 5.5's input ($0.10) costs
    less than Opus 5.5's cache read ($0.20);
  - it resets the cache, so the next call rewrites the top;
  - a summary loses detail, and what it loses is gone from the model's view, though not from the session;
  - a `focus` from a person stays in `system` until the next checkpoint, and costs its tokens on every call.
- **Edge cases:** nothing to compact answers so; a compactor that fails or times out leaves the history as it was and
  names it; `/compact` with no provider says so; the next call still not fitting after a compaction stops with the fix.
- **Restrictions:** the model cannot write to the top through this path; the newest input is never summarised; no
  compaction while the model is streaming.

## Open questions

- Reusing the session's exact prefix for the summary, to hit the cache.
- Server-side compaction where a provider offers it. Not in the first cut, since it would hide the summary from the
  session's record.
- Attaching recent file contents after a checkpoint, as Claude Code does.
