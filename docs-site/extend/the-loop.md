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

## Change the flow: plan, act, verify

The default flow answers one input with one turn. The `node-plan-act-verify` example ([whole at the end of this page](#the-whole-example)) makes one run plan, carry out each step, then check its work, with three of the points above and no change to the pass.

**Plan.** A context section asks the first turn for a numbered plan, and a `tool.before` gate refuses every tool until it exists. `runs` holds each session's plan; no entry is the plan phase:

```ts
contextSections: [{ name: "plan-first", render: (host) =>
  runs.has(keyOf(host)) ? null : "Plan first. Answer only with a short numbered plan, ..." }],
interceptors: { "tool.before": { name: "no-tools-while-planning", mode: "gate", agents: ["main"],
  run: (_payload, host) => runs.has(keyOf(host)) ? null
    : { deny: "plan-act-verify: no tools while planning. Answer with a numbered plan first; tools open at step 1." } } },
```

**Act, then verify.** The driver answers each completed turn. `tasks` is how many the run has completed, so the first is the plan:

```ts
driver: { name: "plan-act-verify", afterTask({ last, tasks }, host) {
  if (tasks === 1) { /* read the numbered lines of `last`, keep at most maxSteps */
    return `Carry out step 1 of ${steps.length}: ${steps[0]}`; }
  const done = tasks - 1;
  if (done < run.steps.length) return `Carry out step ${done + 1} of ${run.steps.length}: ${run.steps[done]}`;
  if (done === run.steps.length) return "Verify: check your work against the plan, step by step: ...";
  runs.delete(key); return null;   // nothing: the run ends
} },
```

Select it, and grant only what it uses (the driver's input reaches the inbox through core, so no `run.send`):

```toml
# config.toml
driver = "plan-act-verify"
[extensions.plan-act-verify]
maxSteps = 6

# the extension's orrery.toml
[requires]
intercept = ["tool.before:*"]
```

Replay all three phases with no model: one `--provider fixture:` per pass, as its README shows.

The pass itself stays core's (decision 0008, decision 0078): the driver only adds input between turns, and core runs every pass, checks every call and holds the budget.

### Limits

- **One extra turn per step,** plus one to verify: a 3-step plan is 5 turns, all on the run's budget. A cap (`maxSteps`, 6) bounds it; the rest of a longer plan is named as not done.
- **It cannot change the pass:** not the model call, the policy check, the budgets or `--max-turns`. A step a policy denies stays denied.
- **A refused plan-phase call is a denial,** so `orrery run` exits `4` when the model tried a tool while planning.
- **Steps count turns.** Input queued mid-run is a turn too and moves the count on.
- **State is the extension's memory.** A cancelled run leaves its plan behind, so the next run's first turn is not gated; a restarted extension forgets the plan and the run ends.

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

## The whole example

`index.mjs` of `node-plan-act-verify`:

```js file=harness/extensions/examples/node-plan-act-verify/index.mjs
```

Its manifest:

```toml file=harness/extensions/examples/node-plan-act-verify/orrery.toml
```
