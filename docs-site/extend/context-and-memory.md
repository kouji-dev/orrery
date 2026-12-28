---
title: Context, compaction and memory
section: Extend
order: 13
---

# Context, compaction and memory

Every pass, the harness builds what the model is sent. Every part has three layers: what core keeps, what Orrery does by default, and what you can replace. Installing an extension changes nothing by itself: a part is replaced only when `config.toml` names it.

```bash
/context                      # in a session: what fills the window, by part
orrery context <session>      # the same, for a script
```

![See what fills the context window](../media/context-window.mp4)

## Three zones

| Zone | Holds | Changes |
|---|---|---|
| **The top** | `system` and the request's tools | At a turn boundary at most |
| **The log** | Messages, tool results, loaded skills, a folder's instructions | Only grows, until a compaction |
| **The tail** | Context sections, for this turn | Every turn |

A provider's cache matches from the start of the prompt, so a change near the top resends everything after it. That is why Orrery loads things by appending.

## What each part does

| Part | Core keeps, whatever runs | Orrery's default | Your override |
|---|---|---|---|
| The top, at the start | What is sent is recorded; project text needs trust | [Base prompt, instruction files](../use/instructions.md), [tool groups](tool-offer.md), [skill index](skills.md) | `systemPrompt`; a builder's `top` |
| The top, between turns | Changes at a turn boundary only, and is recorded | Unchanged until a compaction | A builder's `top` with `everyTurn` |
| The log, inside a turn | The newest input and the round in flight are not edited | What is loaded is appended | A builder's `build`; context sections |
| Which tools | The visible set is the ceiling; every call is checked | Core tools declared, big groups found | `tools.selector`; `tools.hide` and `show` |
| Tool output | 1 MiB per call | Capped, kept in a file, cleared when room is needed | `tool.after`; a builder's edits; the keys |
| Compaction | A checkpoint, recorded with its cost | The `summariser` role, then the top rebuilt | `compactor = "<name>"`; `[agents.summariser]` |
| Memory | The memory tools' names | None | `memory = "<name>"` |

```toml
context = "review-mode"
compactor = "my-summariser"
memory = "notes"
```

## Context sections

A section is text for one turn, placed right after the turn's input and outside the cached log. From state, it costs nothing:

```ts
export default defineExtension({
  contextSections: [{ name: "recap", fromState: "recap" }],   // the extension's own state key, read once a turn
});
```

Or rendered by code, asked under a short deadline once a turn:

```ts
contextSections: [{ name: "branch", render: (host) => "Work on the release branch only." }],
```

Rust: implement `ContextSectionHandler` (`async fn render(&self, at) -> Option<String>`) and register it on the `ExtCtx`.

To see what reached a pass, run with `RUST_LOG=orrery.kernel.context=debug`: each pass logs its top and, under `recalled`, a preview of every section and recalled item.

## Replace the top

How an agent is first constructed, and how it acts between turns, is yours to decide. A builder selected by `context = "<name>"` may answer the top of the prompt:

```ts
contextBuilder: {
  name: "review-mode",
  everyTurn: false,                // true: asked at every turn boundary too
  top({ reason, agent, sections, focus, summary }, host) {
    return [...sections, { name: "mode", text: "Review only. Change nothing." }];
  },
},
```

Rust: implement `answers_top`, `every_turn` and `top` on `ContextBuilderHandler`.

- **When:** `reason` is `start` (each agent, as it starts), `checkpoint`, or `turn` with `everyTurn`.
- **Given:** the sections Orrery's default would send (`base`, `environment`, `instructions`, `tool-groups`, `skills`, a sub-agent's `spawned`, and `focus` after a compaction with a prompt), so a builder can edit them or start over.
- **Answers:** sections in the order to send them, or nothing to keep them. Core adds the tool list when a provider needs one.
- **Deadline:** `limits.interceptorMs."context.top"`, 2000 ms by default. With no answer the last top stays, or the default at the start, and a notice names the builder and the key.
- **Recorded:** each change is a `context.top` entry. `orrery session show <id>` lists them, and `--json` gives the words sent. `orrery replay` re-emits the thread, not the top.

A builder writes text. It cannot add a tool or widen a grant, and every call is still checked. The example is `node-review-mode`:

```js file=harness/extensions/examples/node-review-mode/index.mjs
```

## Edit the log

The same builder may edit each pass. It gets the branch since the last compaction, as entries, and answers edits by entry id:

```ts
contextBuilder: {
  name: "trim-old-tools",
  build(view, host) {
    // view.entries: [{ id, kind, tokens, preview }], view.since: the last entry it was shown
    const stale = view.entries.filter((e) => e.kind === "tool" && e.tokens > 2000).map((e) => e.id);
    return stale.length ? [{ t: "replace", entries: stale, text: "[tool output trimmed]" }] : [];
  },
},
```

Edits are one of three kinds:

| Edit | Does |
|---|---|
| `{ t: "omit", entries }` | Leave these entries out of this pass. |
| `{ t: "replace", entries, text }` | Send `text` in their place. |
| `{ t: "insert", after, text }` | Add `text` after an entry. |

The kernel applies the edits to the log only, and records them as a `context.edit` entry. The session therefore shows, and replays, what the model was actually sent. `build` and `top` are both optional.

## Tool output

A result is capped where it enters the log, at the smaller of `tools.outputShare` of the window (10%) and `tools.outputMaxTokens` (20,000). Past it the model gets the first and last parts, and a line with what is left out and where to read it, in `<state>/output/<session>/<call>.txt`: `Lines 29 to 192 of 200 are left out. The whole output is in <path>: read it with offset 29.` The screen still shows all of it. A failure is cut the same way, and there the screen shows the cut text too.

The agent may read that file, and the log of a background task, wherever the state folder is: only its own session's, and unless a rule of yours says otherwise ([permissions](../use/permissions.md#what-the-agents-own-commands-printed)).

The built-in tools reach any part of a file, with no shell command: `read` with that `offset`, or `grep` on the kept output ([the built-in tools](../use/tools.md#reading-a-long-file)). A result cut inside one long line names no line, only the file.

When the prompt passes `tools.clearAt` of the window (70%), old results are cleared: oldest first, never this turn's, the latest five stay, and only if that frees at least 10% of the window, so the cache rewrite is worth it. A cleared result leaves a line saying what it was and how to get it back. A read says to read it again; output that cannot be fetched again is kept in the file first, and the line gives its path. The thread keeps the original, and one notice says how much was freed.

```toml
[tools]
clearAt = 1     # turns clearing off
outputShare = 0.2
```

A builder named by `context = "<name>"` replaces this policy with its own edits.

## Compaction

![Compact the history, keeping what you name](../media/compact.mp4)

A compaction is a **checkpoint**: the log is replaced by a summary and the top is rebuilt. Nothing before it reaches the model again, though it stays in the session and on screen. Its cost is kept with it and counts toward the turn.

| Who | How |
|---|---|
| You | `/compact [N] [prompt]`, in any client |
| A script | `orrery session compact <id> [--keep N] [--prompt <text>]` |
| The model | `context.compact { upto?, focus?, instructions? }` |
| Orrery | At `compaction.at` of the window, 95% by default, or when the next call would not fit |

A bare number keeps that many recent turns word for word; everything else is the prompt. During a turn, `/compact` waits for the turn to end, and Esc takes it back. A notice appears five points before `compaction.at`.

**The prompt** steers the summary. From you it also goes in the top, as a `focus` section, until the next compaction:

```text
/compact keep the webhook retry; from now on touch only src/webhooks
```

From the model it reaches the summary only, so a tool result cannot write itself into `system` by asking the model to compact.

**The top is rebuilt** in this order, first answer wins: a compactor's reply that carries `top`, then a builder's `top` with `reason: "checkpoint"`, then Orrery's default, which reads the instruction files again and rebuilds the skill index and the tool offer. A compaction inside a turn replaces the log at once, and the top waits for the turn to end.

**What follows the summary,** as part of it: the files read and changed, as paths, and the skills used. File contents are not attached again.

**The marker** in the thread says who asked and which compactor ran. A row gives the prompt: `focus` for yours, `prompt` for the model's, which reached the summary only. When the top is rebuilt, a `top rebuilt` row names the sections it now holds.

The default compactor is the `summariser` role. Its prompt, model and effort are the user's, set in `config.toml`:

```toml
[agents.summariser]
prompt = "Summarise the conversation so the work can continue: decisions, open questions, what changed."
model = "claude-haiku-5-5"

[roles]
summariser = "summariser"
```

For the `summariser` and `compactor` roles the agent's prompt replaces the harness's base prompt; for other roles it is added to it.

An extension compactor, selected with `compactor = "<name>"`, answers the same call, and may answer the top:

```ts
compactor: {
  name: "my-summariser",
  compact({ plan, upto, focus, instructions }, host) {
    return { summary: "…", usage: { input_tokens: 0, output_tokens: 0 }, top: [{ name: "base", text: "…" }] };
  },
},
```

It gets the whole view since the last compaction, nothing dropped, uncut. The default summariser cuts each tool result to 2,000 characters for its own request.

## Memory

Memory is three core tools. Core defines them; the memory extension chosen by `memory = "<name>"` implements them:

| Tool | Does | Checked under |
|---|---|---|
| `memory.save { text, scope }` | Keep something. Answers its id. | `mem.write(<scope>)` |
| `memory.search { query, scope? }` | Find what was kept. | `mem.read(<scope>)` |
| `memory.forget { id }` | Drop it. | `mem.write(<scope>)` |

With no memory chosen, the three tools are not offered. The harness ships no memory implementation: an extension provides one.

```ts
memory: {
  name: "notes",
  save({ text, scope }, host) { /* … return an id */ return "n1"; },
  search({ query, scope }, host) { return []; },
  forget({ id }, host) {},
  // recall({ query }, host) — optional: automatic recall at turn start; none recalls nothing
},
```

## Cost

- A builder costs one round trip per pass with a `build`, and one per ask with a `top`. A builder with no `top` is never asked for one.
- A section from state costs nothing; a rendered one costs one call a turn.
- The compactor costs one model call on the whole history, at full price, since its prompt differs from the session's. Bind `[roles] summariser` to a cheap model to lower it.
- An extension's model calls per turn are capped by `limits.modelCalls` (8 by default); the deadlines are in [Config keys](../reference/config-keys.md#limits).

## What each provider does

| Operation | Claude's newer models | Any other provider |
|---|---|---|
| Add an instruction to the log | A `system` message in `messages` | Text in a user message |
| A section for one turn | A `system` message marked `clear_at` | Text in a user message, sent that turn |
| Load a found tool | `defer_loading` and `tool_reference` | Added to the request's tools, one cache miss |
| Clear old results | Server-side clearing | An edit of the history, one cache miss |
| Rebuild the top | A new `system`; reasoning before it is dropped | A new `system`, one cache miss |

A setup with its own endpoint (`baseUrl`) uses the right-hand column, since a gateway may not take these fields. [Models that take what](../use/providers.md).

## Limits

- **The top does not change inside a turn.** A tool round in flight goes back with its reasoning, and on Claude's newest models that reasoning is bound to the prompt that produced it. Anything decided inside a turn is appended, and a rebuild waits for the turn's end. A found tool is the one exception, on a provider that cannot load by reference.
- **A frozen top means a change to `AGENTS.md` reaches the model at the next compaction or session.**
- **A builder with `everyTurn` costs a round trip per turn** and, if its answer changes, a cache rewrite of everything so far. On Claude's newest models a change of the top also drops the reasoning before it.
- **A window too small for the top and the input stops the turn** with exit code 3 and a message naming what fills it.
- **The token count is an estimate.** When the provider still says the request is too long, the window is measured with the provider's own count and the turn compacts and tries again, once. A second refusal in the same turn fails it.
- **The summariser reads tool calls and results as text,** each result cut to its first 2,000 characters, because its request has no tools.
- **A summary loses detail,** and what it loses is gone from the model's view, though not from the session. A compaction also resets the cache, so the next call rewrites the top.
- **A capped result can hide the line that mattered:** the model has to go to the file.
- **A failure is capped as a result is,** to its first part, with no file kept: a tool that fails with megabytes of text loses the rest.
- **The output folder holds whatever tools printed,** secrets included, like the session store beside it, and takes disk until `orrery session rm`.
- **A clear rewrites the cache from that point once,** and the model may read a file again that it had already read.
- **`grep` skips a file with a NUL byte in its first 1 MiB.** It has no lines to report.
- **A structured result is kept as indented JSON,** so it has lines to read by, unless that takes more than 4 MiB: then it is one line.
- **Binary output has no kind of its own.** `read` decodes a binary file as lossy text, and that text is capped and cleared like any other.
- **A result holding an image is not capped.** An MCP result with an `image` part stays whole up to the 1 MiB ceiling, so a large one costs its tokens until it is cleared or compacted. An image you attach is part of your message, and is neither capped nor cleared.
- **A client that was detached still draws `cleared`.** History is rebuilt with the session's clears. What a provider cleared is told by count, so the rows drawn are the oldest it could clear: the best reading, not its own list.
- **A compaction that fails leaves the history as it was,** says what to do, and is not tried again in that turn.
- **An extension's `context.compact` waits for the next model call.** It arrives from outside the turn, so it runs before the next pass, in this turn or the next. Its prompt reaches the top, as a person's does.
- **The marker's `top rebuilt` row waits for the next turn boundary,** and does not appear when the rebuilt top is the same as the last. It is not redrawn on a resumed session.
- **A `focus` from a person stays in `system` until the next compaction,** and costs its tokens on every call.
- **Server-side clearing on Claude keeps the latest five results,** and cannot promise more of this turn's. Elsewhere the kernel keeps that promise.
- **Server-side clearing on Claude only clears what can be fetched again** (`read`, `grep`, `glob`). Output of `bash` and other tools stays until a compaction, because the server cannot keep it in a file first. A loaded skill is never cleared, on any provider.
- **The window is watched with an estimate, corrected by the model.** Each response says how many tokens the prompt really was, and the next check scales by how far the counter was off. The first request of a process has no such correction, and `/context` shows the plain estimate by part.
- **Edits on Claude's newest models.** Once anything was edited, Orrery asks the API to drop reasoning that no longer holds, so a builder's `omit` and `replace` lose that reasoning rather than fail.
