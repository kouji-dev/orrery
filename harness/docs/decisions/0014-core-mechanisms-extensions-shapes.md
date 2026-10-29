# 0014 · Core gives the mechanisms of multi-agent work; extensions give its shape

**Status.** accepted — settled with the user on 2026-09-26 as the current line; the user expects to refine it (see open questions)
**Date.** 2026-09-26
**Amends.** invariant 13 in [`../vision.md`](../vision.md) §4 (reworded, not weakened); decision [0008](0008-run-and-agents.md) §4 (what "fixed" means); decision [0011](0011-agent-tree-bounded-and-resumable.md) §2 and §4 (guards stay core's; resume becomes an interface); decision [0012](0012-open-questions-as-built.md) row "0011 q1" (resume is no longer automatic for extension agents); `plans/27-runs-agents-extensions.md` steps 3 and 6

> **Amended by decision [0074](0074-calls-say-where-they-run-and-the-bus-grows.md):** the bus (§5) also reports sessions, turns, tools and context.

## Context

Plan 27 put the whole agent tree in core (`orrery-agents`): who spawned whom,
limits, availability, locks, the wait-for graph, routers, ask/reply, parking,
stall reports, cascade and restore. Sub-agents themselves are an extension
(`orrery-ext-subagents`), but every one of them goes through that tree.

The concern: a tree-shaped core means only one way to do multi-agent work. A
flat parallel pool, a pipeline, peers that talk directly, or a debate with a
judge could each be an extension. That only works if core offers mechanisms,
not one shape.

The discussion with the user settled four things:

- **Internal tools are fixed in the sense that extensions cannot change core's
  implementation.** Tools come through the registry. A built-in such as bash
  or read can be overridden by a user's or an extension's own tool of the same
  name, but our code is not modified. The agent-interface tools are core's,
  and no extension replaces them. Tools that belong to one way of working
  (spawning, a pool's `map`, a debate's `vote`) are that extension's, not
  ours.
- **Deadlocks are core's responsibility.** Agents run through the API core
  exports in the context, so core sees who waits on whom. It provides the
  common abstraction — waits, locks, timeouts and a watchdog — out of the box,
  in the DDD sense: core owns the domain, extensions use it. An extension may
  add its own rules on top.
- **Resume is passive.** On resume core restarts the extension and tells it
  so, with the session id. What to redo is the extension's choice. Agents
  given the history are expected to see what is already done. Core only
  enforces the resume interface.
- **The line is exploratory.** This is the separation today; it may move.

## Decision

### 1. Two things were both called "the tree"

| | Lineage: who created whom | Shape: how agents work together |
| --- | --- | --- |
| Form | Always a tree: every agent has one creator, even in a flat pool | Anything: tree, pool, pipeline, peers, debate |
| Serves | Narrowing, budget shares, cascade, resume | Who spawns, when, how many; who talks to whom; how work is split and joined |
| Owner | **Core** | **Extensions** |

### 2. Core owns the mechanisms

| Mechanism | What core guarantees |
| --- | --- |
| **Lineage** | `spawn(creator, spec)`: the child's tools, grant, limits and budget are each a subset of its creator's (invariants 1, 13); recorded in the log |
| **Ceilings** | Total agents, concurrency and lineage depth, whatever the extension asks (invariant 6) |
| **Lifecycle** | Every agent has a status (busy, waiting, idle, parked, stopped); `end`, `cancel` cascading down the lineage; one budget per run |
| **Messaging** | `send(from, to, message, mode)`: through the router, availability, the policy and the log. The router is pluggable; the delivery is core's |
| **Coordination** | Availability, locks and claims, `wait_for`, `ask`/`reply` — each wait with a timeout |
| **Deadlock watchdog** | Every wait, lock and ask goes through core's API, so core keeps the wait-for graph. A cycle is refused before it forms, naming it. A wait past its timeout is woken with a timeout value. An agent idle too long is parked, and one stalled too long is reported to its creator. A run that stops making progress is stopped with a reason |
| **Events** | Every lifecycle, message, wait and lock event is subscribable (§5) |
| **Internal tools** | The agent interface of decision 0008 §4 — `agent_done`, `agent_fail`, `report`, `send_message`, `ask`, `reply`, `list_agents`, `wait_for`, `set_availability`, `escalate`, `claim`, `release`, the action and state tools. `report` and `escalate` go to the **creator**, which exists in every shape. No extension replaces them |

### 3. Extensions own the shape

> Amended by [0030](0030-agents-always-report.md): the report reaches the producer in the waiting call, never only in its queue.

- The tools a model uses to start work in that shape: `spawn_agents`, a
  pool's `map`, a workflow's steps.
- Their own caps, within core's ceilings, resolved as decision 0010 §6 says.
- Routing policy (a registered router) and extra rules on top of core's
  coordination: stricter timeouts, their own lock kinds, their own deadlock
  rule. **Never looser.** Core's watchdog runs whatever an extension adds.
- The UI for their shape, as Tier 2 content; the host's agents panel shows
  lineage and status for every shape.

Several shape extensions can be loaded at once (sub-agents and workflows
already are). They share one lineage and one budget per run.

### 4. Tools: fixed means "not changeable", not "not replaceable"

| Kind | Examples | Can a user or extension replace it? |
| --- | --- | --- |
| Core's agent interface | the tools in §2 | **No.** Core evolves them; they are documented in the generated `agent_tools` section |
| Built-in tools | `builtin.bash`, `builtin.read`, `builtin.write` | **Yes, by name**: a closer layer's tool shadows it, as the registry already does. Our implementation is never modified |
| An extension's shape tools | `spawn_agents` | They are that extension's. Another extension brings its own |

### 5. Hooks are subscribable from anywhere

Core publishes run, agent, message, wait, lock and extension-state events on
one bus. Any extension (native or RPC), the host and clients can subscribe,
filtered by kind.

- A subscriber **observes**. It cannot block or change the event: gates stay
  the kernel's interceptors (translation #1), and extension policies stay
  narrowing only.
- A slow subscriber lags and is told how many events it missed. It never
  slows the run.

### 6. An extension that runs agents implements a lifecycle interface

| Hook | When | Rule |
| --- | --- | --- |
| `on_close(reason)` | The run ends, or the extension unloads | Graceful: stop spawning, let its agents finish or cancel them. A deadline applies |
| `on_force_close()` | The deadline passed, or the person pressed Esc twice | Must return at once. Core then cancels every agent the extension spawned, down the lineage, whatever the extension does |
| `on_resume(session, entries)` | A session with this extension's agents is continued | §7 |

The defaults do the safe thing: close cancels, force close is a no-op before
core's cancel, and resume respawns nothing.

### 7. Resume is an interface, and passive

- Core restores what it owns: the main conversation, the log, and the lineage
  as a record of who existed and how each one ended.
- A tool call cut off mid-flight is closed as interrupted and never re-run
  (decision 0011, unchanged).
- Core **does not respawn** extension agents on its own. It calls the
  extension's `on_resume` with the session id and that extension's entries.
  The extension decides what to restart.
- The default respawns nothing. The creator is told which of its agents were
  interrupted, and the model re-delegates what it still needs. It has the
  history, so it can see what was already done.
- An extension that wants the old behaviour calls core's restore for its
  agents. The mechanism stays; the choice moves.

### 8. Invariant 13, reworded

> **Core owns agent lineage and coordination.** Whoever spawns an agent, core
> records its creator, and the child's grant, limits and budget are each a
> subset of its creator's; cancelling an agent cancels everything it created;
> every message, wait and lock between agents passes through core, which
> enforces policy, logs it and breaks deadlocks. How agents are arranged is an
> extension's.

The guarantees are the same; "tree" becomes "lineage", and the shape is named
as the extension's.

## Consequences

- `orrery-agents` stays in core, reframed as lineage plus coordination. It
  loses nothing it guarantees, and it gains the watchdog's progress check,
  the event bus and the lifecycle calls.
- What moves out of core: nothing that exists today, apart from the resume
  choice. Tree-specific defaults — per-spawn children and depth caps, the
  sub-agent spawn tool — are already in `orrery-ext-subagents`.
- `ExtCtx` gains `events.subscribe(kinds)` and an agents lifecycle
  registration. The RPC protocol and the Node SDK carry them.
- Plan 27 step 6's automatic restore of sub-agents becomes opt-in, through
  `on_resume`.
- **The proof of the line:** a second shape extension, a flat parallel pool,
  built only on the core API. If it needs anything tree-specific, the API is
  still tree-shaped and gets fixed.
- Ruled out: an extension changing core's agent tools, or loosening core's
  ceilings, timeouts or watchdog. A subscriber blocking the run.

## Open questions

1. **The exact line.** Explicitly exploratory: it moves by a new decision
   when a shape extension shows it is wrong.
2. **The run blackboard** (0012 open question 2). Peers and swarms need shared
   keys to post and read. Not decided; extension state with `run` visibility
   is what exists.
3. **The watchdog's progress rule.** What counts as "no progress" (no model
   call, no tool result, no message for N seconds while nothing waits on the
   person), and its default.
4. **Close deadlines.** The default grace before force close.
5. **Overriding built-in tools, per workspace.** Whether a workspace layer may
   shadow `builtin.bash`, or only the user layer.
