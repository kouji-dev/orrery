---
title: How the loop works
section: Extend
order: 11.5
---

# How the loop works

Orrery's loop has three units, one inside the other. Each has its own points where an extension can act, and core keeps the rest.

| Unit | What it is | Ends when |
|---|---|---|
| **Run** | A task: it starts on an input, and input sent while it is busy joins it. | Every agent is idle, every inbox is empty and nothing holds it. It can also stop early as cancelled, out of budget, over a limit, denied or failed. |
| **Turn** | One input and the work it causes. | The model answers without calling a tool. |
| **Pass** | One model call and the tools it asks for. | Its tool results are in. |

A run has one main agent and any number of sub-agents. Each agent runs its own turns and passes the same way, and a sub-agent's prompt is built by the same code as the main agent's, with its own text added.

## One turn, in order

1. **The turn starts.** The top is answered here if this boundary calls for it: an agent's first turn, the first after a compaction, or every turn with a builder that asks. Memory, when one is chosen, is recalled and written to the session. Your input joins the log, and today's date when it changed.
2. **A pass starts:**
   1. The budget is checked. A limit reached stops the run.
   2. Input sent to steer the turn joins here.
   3. **The context is built:** the top, then a cache breakpoint, then the log, the newest input, and this turn's context sections right after the turn's input.
   4. `context.build` interceptors and the context builder add their edits. With no builder, old results are cleared past `tools.clearAt`.
   5. **The fit check.** Past `compaction.at`, or if it does not fit, the compactor runs. If it still does not fit, the turn stops and says what fills the window.
   6. `provider.before` may change the request's options.
3. **The model is called,** and its answer is streamed.
4. **Each tool call:** `tool.before`, then the policy check, then the tool, then `tool.after`. The result is capped and joins the log.
5. **If the model called a tool,** a folder's instructions it just reached join the log, and the next pass starts. If not, the turn ends.
6. **After the turn,** a driver may add input. The inbox decides what is next: another input starts a new turn, and an empty inbox with nothing holding it completes the run.

Nothing returns "continue". An extension adds input or takes a hold, and core checks the rule again, so a loop that always adds input still stops at its budget.

## Who can change what

| Point | How | It may |
|---|---|---|
| The top, at the start | The `systemPrompt` and `systemPromptAppend` keys; `AGENTS.md`; an extension's `promptSections`; a builder's `top` | Replace or add to the base; answer the whole of it ([Project instructions](../use/instructions.md), [Replace the top](context-and-memory.md#replace-the-top)) |
| The top, between turns | A builder's `top` with `everyTurn` | Change it at a turn boundary, and pay for the cache rewrite |
| The top, at a compaction | A prompt; a compactor's `top`; a builder's `top` | Rebuild it |
| The log, each pass | `context = "<name>"`, `context.build` | Leave out, replace or insert by entry id, and it is recorded ([Context, compaction and memory](context-and-memory.md)) |
| Text for one turn | `contextSections` | Add text after the turn's input |
| Which tools are declared | `tools.hide`, `tools.show`, `[tools] selector`, `tools.deferAt` | Narrow the visible set; choose what is found by search ([Which tools the model sees](tool-offer.md)) |
| When to compact | `/compact`, `orrery session compact`, `context.compact`, `compaction.at` | Compact, with a prompt |
| The summary | `compactor = "<name>"`, `[agents.summariser]` | Answer the summary |
| The request | `provider.before` | Change options, never the messages or the tools |
| A tool call | `tool.before`, `tool.after` | Refuse it, change its input or its result, or answer it ([Interceptors](interceptors.md)) |
| Memory | `memory = "<name>"`, `memory.recall` | Provide the memory tools; filter what is recalled |
| Between turns | `driver`, `run.send` | Add input ([Input, timers and questions](run-and-person.md)) |
| Anywhere | The bus | Watch only |

Core keeps the rest for every harness: the policy check on every call, the recording of what was sent, the budgets, the agent tree, and that the top holds still inside a turn.

## The same words in other agents

| Elsewhere | In Orrery |
|---|---|
| Pi's turn, one model request and its tool calls | A **pass** |
| Pi's agent run, `agent_start` to `agent_end` | A **turn** |
| Until Pi's `agent_settled` | A **run** |
| Pi's `deliverAs: steer / followUp / nextTurn` | `SendTarget::Steer / Queue / Inject` |

## Limits

- **The top holds still inside a turn,** whatever runs: a round in flight goes back with its reasoning, and that reasoning is bound to the prompt that produced it.
- **Orrery's own default keeps the top frozen until a compaction.** A change to `AGENTS.md` reaches the model then, or at the next session.
- **A turn can stop on what does not fit.** The message names what fills the window and a fix that works: `/context`, or a model with a larger window.
- **Compaction inside a turn replaces the log at once,** and the top waits for the turn's end.
- **Steering joins at a pass boundary,** so it waits for the tools already running.
