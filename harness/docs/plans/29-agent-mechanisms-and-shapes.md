# 29 · Agent mechanisms in core, shapes in extensions

**Goal.** Any way of arranging agents — a tree, a flat pool, a pipeline, peers
— can be built as an extension on one core API. Core owns lineage, ceilings,
lifecycle, messaging, coordination and a deadlock watchdog. Events are
subscribable from anywhere. An extension that runs agents closes gracefully
or by force, and decides what to redo on resume. Decision
[0014](../decisions/0014-core-mechanisms-extensions-shapes.md).

**Covers.** Amends `plans/27` steps 3 (the tree) and 6 (resume). Builds on
plan 27 (built). Independent of plan 28 (personas), which uses only
`ctx.agent` and a spawn's `agent` field.

**Crates and packages.** `orrery-agents` (watchdog, lineage naming, events,
restore on request), `orrery-ext-api` (`ExtCtx` events and the agent
lifecycle), `orrery-host` and `orrery-host-rpc` (lifecycle calls, events over
the wire), `@getorrery/ext-sdk`, `orrery-harness` (close, force close and resume
wiring), `orrery-ext-subagents` (implements the lifecycle), a new
`orrery-ext-pool` (the proof), every client for the panel's labels.

---

## Impact check

| Touches | Holds? |
| --- | --- |
| Invariant 13 | **Reworded** by decision 0014 §8: "tree" becomes "lineage"; every guarantee kept, and deadlock breaking named. `vision.md` §4 already changed with the decision |
| Invariant 6 — every loop terminates | Holds and gains a progress check: ceilings, budget, wait timeouts and the watchdog stop a run no extension stops |
| Invariant 1, 2 | Holds. Events are observations; gates stay interceptors; extension policies stay narrowing |
| Invariant 5 — dependency direction | Holds. Shape extensions depend only on published crates; the pool proves it |
| Invariant 10 — extension API stable | Holds. `ExtCtx` gains calls; the lifecycle hooks have defaults; RPC additions are optional fields |
| Translation #1 — interceptors do no I/O | Unchanged. Subscribers are not interceptors |
| Decision 0008 §4 | Clarified: core's agent tools cannot be replaced; built-ins can be shadowed by name |
| Decision 0011 §4 / 0012 "0011 q1" | Changed: core no longer respawns extension agents on its own; `on_resume` decides |

**UX check.**
- **Force close:** Esc once cancels the run, as today. Esc again while agents
  are still closing forces it. The dock says "closing 3 agents… esc again to
  force", then "stopped". It never hangs.
- **Watchdog:** a broken cycle or a stopped run names the agents and what each
  waited on. No bare "deadlock".
- **Resume:** after `--continue`, the thread shows "3 sub-agents were
  interrupted: reviewer-1, …" under the main agent's last message. The main
  agent decides whether to redo them. There is no silent respawn.
- **Panel:** shows lineage (creator, status, waiting on) for every shape. A
  pool shows as a flat list under its creator.
- **80/40 columns, mono:** status words, not only colour; lines truncate the
  task first.

**DX check.**
- **Discoverable:** `orrery ext show <id>` lists an extension's subscriptions
  and whether it implements the lifecycle. The pool extension is the worked
  example of a second shape.
- **Loud mistakes:** a subscriber that lags gets a `Lagged { missed }` event.
  An extension whose `on_close` overruns its deadline is named in the log and
  the dock. An extension that asks past a ceiling gets the ceiling's key.
- **Declarative where it can be:** caps and timeouts are config keys; the
  lifecycle has safe defaults, so a simple extension implements nothing.

---

## How it is built

Each step lands with its tests, run in both modes (the TUI through ConPTY;
`run -p` / `--json` / `serve` + `attach`), with the fixture provider only.

0. **Docs.**
   - Invariant 13 in `vision.md` §4 is already reworded, with the decision.
   - Add "Amended by decision 0014" notes to 0011 §4 and plan 27 steps 3 and 6.
   - Regenerate the `agent_tools` section so `report` and `escalate` say
     "creator".
1. **Name it lineage.**
   - `AgentInfo.parent` gains a `creator` alias on the wire, and the panel and
     docs say "created by". The field name stays, for compatibility.
   - Audit `orrery-agents` for tree-only assumptions in anything an extension
     reaches through `AgentsFacade`, and remove them.
   *Tests:* existing `agents.rs` unchanged and green.
2. **The event bus.**
   - `ctx.events.subscribe(kinds)` gives a stream of run, agent, message,
     wait, lock and ext-state events.
   - Bounded per subscriber; a subscriber that falls behind gets
     `Lagged { missed }`.
   - The same over RPC (`events/subscribe` and notifications) and in the Node
     SDK.
   *Tests:* a native subscriber sees a spawn, a message and an end in order;
   an RPC subscriber sees the same; a stalled subscriber lags and the run's
   timing does not change.
3. **The watchdog.**
   - Every wait (`wait_for`, `ask`, a lock) carries a timeout, from config
     with a ceiling.
   - The wait-for graph covers waits, asks and locks alike.
   - A run-level progress check stops a run whose agents all wait with
     nothing left to wake them, with `RunStop::Failed`. The reason names the
     agents and their waits.
   *Tests:* a three-agent cycle across `ask` and a lock is refused, naming
   it; a wait times out as a value; a run where everything waits on nothing
   stops with the named reason.
4. **The lifecycle interface.**
   - `AgentLifecycle { on_close, on_force_close, on_resume }`, registered
     with `ctx.agents.lifecycle(...)`, with defaults.
   - Core records which extension spawned each agent.
   - On run end or unload: call `on_close` with a deadline
     (`[agents] close_grace`, default 5 s). Past the deadline, or on a
     second Esc: `on_force_close`, then cancel everything the extension
     spawned, down the lineage.
   *Tests:* an extension that ignores close is force-closed at the deadline;
   a second Esc forces at once; after force close no agent of that extension
   is alive.
5. **Resume as an interface.**
   - `--continue` restores the main conversation and the lineage record,
     then calls each extension's `on_resume(session, its entries)`.
   - The default respawns nothing and puts an "interrupted: …" note to each
     creator.
   - `orrery-ext-subagents` implements `on_resume` by respawning nothing, so
     its model re-delegates. Core's `restore` stays available to an
     extension that wants it.
   *Tests:* `orrery-harness/tests/resume.rs` and `orrery-cli/tests/resume.rs`
   — interrupted sub-agents are reported and not respawned; an extension
   that calls `restore` gets its agents back; a cut-off tool call is still
   closed as interrupted.
6. **Built-in tools can be shadowed, core's agent tools cannot.**
   - Verify the registry's by-name shadowing for `builtin.*`, and document it.
   - Registering a tool with a core agent tool's name is refused, naming the
     tool.
   *Tests:* a user-layer `builtin.bash` shadows ours; an extension
   registering `agent_done` is refused.
7. **The proof: `orrery-ext-pool`.**
   - A flat pool: `map { tasks, max_parallel }` spawns agents under its caller
     and joins their results.
   - Built only on `AgentsFacade` and `ExtCtx`. Its own cap (`max_parallel`)
     sits under core's ceilings.
   - If anything it needs is tree-specific, fix the core API in this step and
     note it in the plan's State section.
   *Tests:* `orrery-cli/tests/pool.rs` — a fixture stream maps four tasks
   with `max_parallel = 2`, never more than two run at once, results come
   back in order, and cancelling the run cancels all four.
8. **Clients.**
   - The panel says "created by".
   - The dock shows "closing N agents… esc again to force".
   - Resume's interrupted note is a thread line.
   - The conformance fixture covers a closing run and a resumed one.
   *Tests:* ratatui and ink snapshots; the ConPTY run of close, force close
   and `--continue`.
9. **Verify.**
   - `cargo xtask deps-check`: the pool depends only on published crates.
   - Clippy `-D warnings` on every touched crate.
   - `running-locally.md` gains close, force and resume.

## Open questions

The ones decision 0014 leaves open: the exact line, the run blackboard, the
watchdog's progress rule, close deadlines, and shadowing built-ins per
workspace.

## State

> **2026-09-27: the pool extension was removed** at the user's request: it was an example, not a feature asked for. Its proof stands in the record below and in decision 0014; core's `join`, which it surfaced, stays (the `agents` extension's attached spawn uses it).

Built, 2026-09-26. Each step landed with its tests, checked in both modes (the
real ratatui and Ink TUIs through ConPTY; `run -p` / `--json`), fixture
provider only.

| Step | Where | Tests |
| --- | --- | --- |
| 0 · docs | `agent_tools` says "creator"; reference regenerated; amended notes (with decision 0014) | `the_reference_doc_matches_the_code` |
| 1 · lineage | `AgentInfo.parent` reads as `creator` too; the panel names a creator that is not main (`by sub-1 · …`) | proto `an_agent_s_creator_reads_as_parent`; CLI `the_panel_shows_lineage_and_closing` |
| 2 · event bus | `orrery-ext-api` `events.rs` (`EventBus`, `EventKind`, `Received::Lagged`); `ExtCtx::events()`; the harness publishes every tree event and run start/end/resume; RPC `events/subscribe` · `events/unsubscribe` · `events/event`; Node `ctx.events.subscribe`; `context-api.json` gains both calls | `events` unit tests; `mechanisms.rs` `an_extension_subscribes_…`; host-rpc `a_node_guest_subscribes_…`; the context-API conformance in Rust, RPC and Node |
| 3 · watchdog | `Timing.progress`; `Agents::watch_progress` stops a run where nothing works and something waits (`RunStop::Failed` `no-progress`, naming the waits); lock events; a stopped run now ends every wait (`until`, `wait_for`) | `a_run_where_nothing_can_make_progress_…`, `a_busy_run_is_left_alone`, `a_cycle_across_asks_and_a_lock_…` |
| 4 · lifecycle | `orrery-ext-api` `lifecycle.rs` (`AgentLifecycle`, `Close`); `ExtCtx::lifecycle`; spawns recorded by owner (`SPAWN_OWNER`, entry `owner`); `Harness::close_agents`; `[agents] closeGrace`, `waitTimeout`; the CLI's cancel asks first and a second cancel forces | `an_extension_that_lingers_is_forced_at_the_grace`, `forcing_does_not_wait_…`, `by_default_…_cancelled_at_once`; real TUI: Esc stops sub-agents in both clients |
| 5 · resume interface | the harness restores the lineage as a record, asks each owner's `on_resume`, and tells the creator (inbox and the thread, via the bus); the Ink/external path now auto-continues too | harness `resume.rs` (both cases); real TUI in both clients: kill mid-run, `--continue` names the interrupted |
| 6 · reserved names | `Registry::reserve`; core's agent tools reserved at build; built-ins still shadowable | tools `built_ins_shadow_by_name_but_reserved_names_are_refused`; `mechanisms.rs` asserts the reservation in a built harness |
| 7 · the pool | new `extensions/crates/orrery-ext-pool`: `pool.map` over `spawn` + `join` + `limit_exceeded` only; core gained `join` (and `SpawnRequest.joined`, so a fast agent's report is never lost to its creator's inbox) | pool unit tests; CLI `tests/pool.rs`; `the_pool_never_runs_more_than_it_was_asked_at_once` |
| 8 · clients | the panel's lineage and closing line in both clients; conformance fixture `ui-agents-closing` (27 scenarios) | ratatui snapshot, orrery-client, sdk-ts, Ink conformance |
| 9 · verify | `cargo xtask deps-check` (the pool depends only on published crates); clippy `-D warnings` on every touched crate | — |

**What the proof found.** The pool needed one mechanism core lacked: waiting
for one agent and taking its report (`join`), with the report kept for the
joiner even when the agent ends before the join begins. Nothing
tree-specific: the pool never names a parent-child rule.

**Not built:**

- `orrery-ext-subagents` registers no lifecycle: the defaults (cancel on
  close, respawn nothing) are the ones step 5 asks for.
- A client cannot subscribe to the bus over the control wire; extensions can
  (native and RPC), and the host itself does.
- A graceful close that tells the agents to wrap up (a `Close::Wait`
  extension that steers them) — no built-in extension asks for one yet, so the
  closing line shows only for such an extension; the default closes at once.
- Open questions of decision 0014 stay open: the exact line, the run
  blackboard, the watchdog's rule beyond "nothing works and something waits",
  per-workspace shadowing of built-ins.
