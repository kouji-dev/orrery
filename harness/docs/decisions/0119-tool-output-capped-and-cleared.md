# 0119 · Tool output: capped, kept in a file, cleared when room is needed

**Status.** accepted · 2026-11-06 (the user, in session; built by [plan 49](../plans/49-the-context-the-model-is-sent.md))
**Date.** 2026-11-06
**Amends.** the kernel's tool budget (decision [0032](0032-sub-agents-fire-and-forget.md) §3 stands for time).
Built on [decision 0115](0115-context-core-default-override.md).

## Context

Recorded from v0.3.2 against a local mock model:

- The only ceiling is 1 MiB a call (`ToolBudget::new(.., 1 << 20)`). A 200 KB read sent about 54k tokens.
- On a 20k window a 20 KB read worked, and a 30 KB read stopped the turn at about half the window. The cause is
  not found yet. The message pointed at `[budget] maxTokens`, which is not the problem.
- Nothing clears old results. They leave only when a compaction replaces them.

What unloading pays, at Opus 5.5's prices:

| Remove | With this after it | Calls to pay back the rewrite |
|---|---|---|
| 20k | 40k | 48 |
| 300k | 200k | 16 |

So unloading is mainly for room. Re-reading 50k costs $0.01 a call; 500k costs $0.10.

## Decision

### 1. A result is capped where it is made

- **The cap:** the smaller of `tools.outputShare` of the window, 10% by default, and `tools.outputMaxTokens`,
  20,000 by default.
- **Over the cap:** the model gets the first and last parts and a line with the full output's path, in
  `<state>/output/<session>/<call>.txt`.
- The 1 MiB ceiling stays as the hard limit. `tool.after` can rewrite a result as today.

### 2. Old results are cleared when room is needed

- **When:** the prompt passes `tools.clearAt` of the window, 70% by default. `tools.clearAt = 1` turns it off.
- **Which:** oldest first, never this turn's, and never fewer than 10% of the window at once, so that the cache
  rewrite is worth it. The latest 5 results stay.
- **What replaces one:** a line that says what it was and how to get it back:
  `[cleared: read src/a.ts, 412 lines. Read it again if you need it.]` Output that cannot be fetched again is kept
  in the file from §1 first, and the line gives its path.
- **Recorded:** a `context.edit` entry. The original stays in the session.
- **On screen:** the thread keeps the original, the tool line says `cleared`, and one notice says how much was
  freed.

### 3. The provider carries it out

Decision 0115 §6: server-side clearing where a provider has it, reading what it reports it cleared; else an edit
of the history, with one cache miss.

### 4. Overrides

`context = "<name>"` replaces this policy with its own edits, and the keys tune it.

## Consequences

- **`orrery-kernel`:** the cap applies where a tool's outcome enters the log, relative to the model's window. The
  clearing policy is the default shaper, behind the same seam as a builder.
- **`orrery-harness`:** the output folder, removed with its session.
- **The stop message** says the context does not fit, names what fills it, and gives a fix that works.
- **Every client:** the capped and `cleared` tool lines and the notice (`H2-Agent-13-toolcard`,
  `H2-Context-17-ctxmeter`).
- **Costs and drawbacks:**
  - the model may read a file again that it had already read, which costs a call;
  - a capped result can hide the line that mattered, so the model has to go to the file;
  - the output folder holds whatever tools printed, secrets included, like the session store beside it, and takes
    disk until the session is removed;
  - a clear rewrites the cache from that point once.
- **Edge cases:** a window too small for even the cap and the top stops with the fix; binary output keeps its existing
  handling; an image is not capped by this rule; a result cleared while a client is detached is drawn `cleared` when
  it attaches.
- **Restrictions:** never clears the round in flight, a person's message, or instructions.

## Open questions

- Clearing when the provider's cache has already expired, when a rewrite costs nothing extra. Not in the first cut.
- Choosing by price rather than by share, since `[prices]` makes that possible.
