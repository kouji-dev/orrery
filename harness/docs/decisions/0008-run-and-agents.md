# 0008 · A run is the task; agents work inside it and talk through core

**Status.** accepted — settled with the user on 2026-09-26; the open questions below are not
**Date.** 2026-09-26
**Amends.** decision [0001](0001-harness-creator-target.md) and [`../vision.md`](../vision.md) Q1 (with [0009](0009-core-owns-the-boundary.md), answers *how* the flow becomes the user's); `architecture.md` §4.6 (the loop is one agent's driver inside a run); `plans/05-kernel-loop.md` (`run_turn` is no longer the unit)

## Context

The kernel runs one input to one end: `Kernel::run_turn(lease, TurnInput,
cancel)` (`orrery-kernel/src/turn.rs:628`). Nothing can reach a turn while it
runs:

- There is no mid-turn input anywhere — kernel, harness, host or wire. A
  second submit on a busy branch fails at `store.lease` with `BranchBusy`
  (`orrery-session/src/lease.rs:206-219`), surfaced as a kernel error
  (`orrery-harness/tests/end_to_end.rs:261-273`).
- The only queue is inside one client: ratatui holds typed lines until the turn
  settles (`clients/ratatui/src/app.rs:107, 619-630`). `queue` and `steer`
  exist only as UI element names.
- The `turn.end` verdict is discarded (`turn.rs:722`), so nothing outside the
  kernel can keep work going.

The DeepSeek harness ([`../research/deepseek-harness.md`](../research/deepseek-harness.md))
shows the shape we lack: a stable agent handle; one inbox whose `steer`,
`followup` and `inject` are presets of a single `send(message, target, wake)`;
turn-stop listeners that add input instead of returning a verdict; outer loops
as drivers of the agent. It also shows what we will not copy: an agent handle
fused with its only loop implementation (`ReactLoopAgent`), and a continuation
loop nothing caps (`hooks-claude-code/src/index.ts:275`,
`TODO(stop-loop-guard)`).

## Decision

### 1. A run is the task

A **run** starts on an input ("work on spec X") and lasts until a stop reason.

- Input to a busy run **joins it**. Input after a run has stopped starts a new
  run.
- A run **completes** when every agent in it is idle, every inbox is empty and
  no hold is taken.
- A run **stops early** with a value, never an exception (invariant 11):

  | Stop reason | When |
  | --- | --- |
  | `Completed` | The rule above |
  | `Cancelled{reason}` | The person, a parent, a shutdown |
  | `BudgetExhausted{kind}` | Tokens, cost, time or steps, at any level |
  | `LimitExceeded{key, asked, limit}` | A request above a configured cap (decision [0010](0010-extensions-register-at-runtime.md) §6) |
  | `Denied{rule}` | A denial the policy marks as stopping the run |
  | `Failed{code, message}` | Anything else that blocks the run |

- > Amended by [0027](0027-attached-and-background-tasks.md) §4: a background process belongs to the session and is not a hold.

  **A hold** keeps a run alive while something works outside a model step — a
  sub-agent, a background process, a timer. Whoever takes it releases it;
  cancelling the run releases every hold.
- **Data decides.** Nothing returns "continue". A hook, a driver or an agent
  adds input or takes a hold, and core re-checks the completion rule. Listener
  order cannot change the outcome, and the budget is checked on every step, so
  a listener that always adds input still stops at the cap (invariant 6).

### 2. Agents are the workers inside a run

- An **agent** is an LLM worker with its own conversation, inbox, status and
  budget share. A run has one **main** agent (the root) and any number of
  **sub-agents**, which may spawn their own: the agents of a run form a
  **tree**.
- **Status:** `Idle`, `Busy{task}`, `Waiting{on}`, `Parked`, `Stopped{reason}`.
- **Availability** is the agent's own call, and decides what a message to it
  does:

  | Availability | `steer` to it | `queue` to it |
  | --- | --- | --- |
  | `open` | folded into its next step | runs after its current task |
  | `focused` | becomes a `queue`; the sender is told | runs after its current task |
  | `closed` | only from its parent or the person | only from its parent or the person |

- **A lock** gives priority. The holder of an agent's lock may steer it even
  when it is `focused`. Waiters queue first in, first out, with a timeout. A
  lock is released when dropped or when the holder's run stops. A cycle of
  waits anywhere in the run fails every wait in it, naming the cycle.
- `is_busy` and `when_idle` report and wait; they reserve nothing. Only a lock
  reserves.

### 3. Every message goes through core

| Mode | Effect at the target |
| --- | --- |
| `steer` | Added to its next step, subject to availability and locks |
| `queue` | Runs after its current task (a follow-up) |
| `inject` | Added to its context without waking it |
| `ask` | A `queue` with a correlation id; the sender waits, with a timeout, for a `reply` |
| `report` | A `queue` to the sender's parent |
| `broadcast` / `subscribe` | Topics inside the run |

- Every message records its sender, mode and result — `delivered`, `queued`,
  `redirected` or `rejected` — passes the policy, and is logged.
- **A router** decides where a message goes: an extension contribution
  `route(envelope, run_view) -> Deliver | Queue | Redirect(agent) | Reject{reason}`.
  The default router follows availability and locks. "Siblings never talk
  directly; everything goes to the parent" is a router.

### 4. Agents get a fixed set of internal tools

Core gives every agent the same tools to act on its run. A harness cannot
replace or redefine them — they are the agent interface, as the phases are the
kernel's — but they pass the policy like any tool (invariant 2), and a tool
that cannot apply is not offered (an agent with no parent has no `report`).

| Tool | Does |
| --- | --- |
| `agent_done(summary)` | Ends this agent's task, with a result for its parent |
| `agent_fail(reason)` | Gives up, with the reason |
| `report(message)` | Queues a message to the parent |
| `send_message(to, message, mode)` | `steer`, `queue` or `inject` to another agent, through the router |
| `ask(to, question)` / `reply(id, answer)` | A question and its answer between agents |
| `list_agents()` | The run's agents, with status and availability |
| `wait_for(agents, any \| all)` | Suspends this agent until they are idle |
| `set_availability(open \| focused \| closed)` | Marks this agent busy or open |
| `escalate(question)` | Asks the person, through the dock (decision [0004](0004-prompt-dock-and-caret.md)) |
| `claim(resource)` / `release(resource)` | Claims a file or area; a second claim is refused before the edit, naming the holder |
| `list_actions()` / `call_action(extension, action, args)` | Extensions' exposed actions (decision 0010 §4) |
| `read_state(extension, key)` | An extension's shared state (decision 0010 §3) |

Spawning is **not** an internal tool: sub-agents are an extension, which
registers its own tool (decision [0009](0009-core-owns-the-boundary.md)). The
user shapes how an agent uses these tools through the system prompt; a
generated `agent_tools` prompt section documents them.

### 5. The APIs

- **Run** (`ctx.run()`): `id`, `status`, `stopped`, `cancel` (cascades to every
  agent), `agents`, `main`, `hold(why)`, `blackboard`, `claims`, `usage`,
  `budget`.
- **Agents** (`ctx.agents`, `Agent`): `current`, `get`, `list(filter)`,
  `is_main`, `is_sub`, `parent`, `children`, `status`, `is_busy`, `when_idle`,
  `availability`, `spawn(spec)` (decision [0011](0011-agent-tree-bounded-and-resumable.md)),
  `lock(opts)`, `try_lock`.
- **Messaging:** `steer`, `queue`, `inject`, `ask`, `report`, `broadcast`,
  `subscribe`, `wait_for`, `wait_all`, `wait_any`.

Every call is also a wire call, so an extension in any language and every
client gets the same API ([`plans/20`](../plans/20-every-kind-on-the-wire.md)).
The person's input reaches a run through the same `send`, from any client.

## Consequences

- `orrery-kernel` gains a run: inbox, holds, agent tree, stop rule. `run_turn`
  becomes one step of an agent's driver. Plan 05 is rewritten by plan
  [27](../plans/27-runs-agents-extensions.md).
- The control wire gains a send request with a target; the ratatui queue moves
  into the host, so every client steers and queues the same way.
- `turn.end`'s discarded verdict goes; continuing is a message.
- Each internal tool gets a generated reference and a fixture.
- Every client draws the run's agents, their status and "waiting on X", with a
  conformance fixture (invariant 12, decision 0007).

## Open questions

1. **Across runs.** May an agent message another run's agents, or only its own?
2. **The main agent while busy.** `open` (the person steers it, as the best
   agent CLIs do) or `focused`? Proposed: `open`, and the person's steer always
   passes availability.
3. **Siblings and invariant 7.** A message between siblings is input that
   passes the policy and the log, not a memory read. Proposed: allowed.
4. **Blackboard and claims.** Proposed: core mechanism (run-scoped keys,
   claims that refuse a clash), so orchestrators do not each reinvent it.
5. **Is a denial fatal by default?** Proposed: a value the model sees; the
   policy may mark a denial as stopping the run.
