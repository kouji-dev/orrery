# 27 · Runs, agents and extensions — the turn becomes a run, sub-agents leave core

**Goal.** A person can steer, queue and cancel a run while it works; agents in
a run form a tree that talks through core, costs nothing while it waits,
cannot run away and resumes whole after a close; everything an extension
offers — tools, commands, actions, state, routers, drivers — is registered at
runtime from a one-line declaration; and sub-agents and workflows are an
extension on those APIs, not core. Decisions
[0008](../decisions/0008-run-and-agents.md),
[0009](../decisions/0009-core-owns-the-boundary.md),
[0010](../decisions/0010-extensions-register-at-runtime.md),
[0011](../decisions/0011-agent-tree-bounded-and-resumable.md).

**Covers.** Q1 in [`../vision.md`](../vision.md). Rewrites the loop of
`plans/05`; amends `plans/06` (the manifest), `plans/11` (sub-agents,
workflows), `plans/19`, `plans/20` (T3), `plans/21` (commands). Builds on
`plans/25` (decision 0006), which lands first.

**Crates and packages.** `orrery-kernel` (run, inbox, driver), `orrery-proto`
(stop reasons, wire requests, entries), `orrery-session` (run entries, resume),
`orrery-router` (`bind_scope` moves to core spawn), `orrery-policy`,
`orrery-ext-api` (`ExtCtx`), `orrery-host`, `orrery-host-rpc`,
`orrery-config` (`[extensions.<id>]`), `orrery-harness` (facade),
`orrery-cli` (commands, control, session), `orrery-orchestrator` → an
extension, new `orrery-ext-subagents`, every client.

---

## Impact check

| Touches | Holds? |
| --- | --- |
| Invariant 1 — capability rule | Holds. Messages, actions, spawns and internal tools are calls the policy checks; nothing issues a capability outside the engine |
| Invariant 2 — communication rules | Holds. Steering is an intent (`run.send`); clients still render, not interpret; every internal tool is checked before dispatch |
| Invariant 5 — dependency direction | Holds, and is the constraint on the orchestrator move (risk review A, R1) |
| Invariant 6 — every loop terminates | Holds and widens: the budget is checked on every step of every agent; "data decides" means a listener cannot extend a run past the cap; depth, fan-out and subtree budgets bound recursion |
| Invariant 7 — memory | Holds. Visibility follows the agent tree, enforced by `orrery-memory/src/visibility.rs`; a sibling message is input, not a read (0008 open question 3) |
| Invariant 8 — roles | **Fixed, not only kept.** Today's real sub-agent path skips `bind_scope` (`orrery-harness/src/steps.rs:229-231`). Core's one spawn path applies it to every spawn |
| Invariant 10 — extension API stable | Holds. `[provides]` becomes optional (old manifests stay valid); every new `ExtCtx` call and wire request is additive on `#[non_exhaustive]` types |
| Invariant 11 — denial is a value | Holds. Every stop reason, refusal, limit and timeout is a value |
| Invariant 12 — chrome is the host's | Holds. The agents view and waiting states are host-declared elements; an extension's sub-agent UI is Tier 2 |
| Invariant 13 — core owns the agent tree (new, 0009) | This plan implements it |
| Decision 0003 — config is the setup | `[extensions.<id>]` tables are keys; the extension's caps are keys; a theme toggled by an action writes a key |
| Decision 0006 — session thread | Extended with run entries (0011 §3); resume depends on it |
| Translation #1 — interceptors cannot do I/O | Unchanged here. Async gates are an open question (0009 q2) |

**UX check.**
- **First frame:** unchanged. A busy run shows its main agent's state and, once
  sub-agents exist, one line per agent (name, status, what it waits on).
- **Keys while busy:** Enter steers the main agent (or queues, if it is
  focused, and says so in the dock); Esc cancels the run; a queued message
  shows in the dock until it runs.
- **Waiting:** "waiting on sub-2 (lock)", "parked", "stalled 3 min" — never a
  bare spinner.
- **Failure:** a stop reason says what to do: `LimitExceeded` names the key and
  the file; a deadlock names the cycle.
- **Empty:** no sub-agents, no agents panel. **80/40 columns, mono:** the agent
  lines truncate the task first, then the name; status is a word in mono.
- **No jump:** a new agent line appears below the thread without moving
  scroll.
- **Compared with the best agent CLIs:** Claude Code and Codex steer a busy
  agent; none shows a tree of agents with waits and locks. We show it because
  it is the thing a person cannot otherwise see.

**DX check.**
- **Discover:** `orrery ext show <name>` prints what an extension registered;
  `list_agents` and `list_actions` show agents the same thing; the internal
  tools have a generated reference.
- **Names:** `steer`, `queue`, `inject`, `ask`, `report`, `hold`, `lock` —
  the words people already use.
- **Loud mistakes:** a bad config key fails at `activate`, naming the extension
  and the key; a wrong action argument names the field; a spawn above a cap
  names the key.
- **Examples and fixtures:** a theme extension (state and an action), a
  sub-agent extension (the built-in one), a "sibling → parent" router, each
  with a fixture a test runs.
- **Declarative:** an orchestrator never reimplements locks, waits, limits or
  persistence — core has them.

---

## What exists today

| Area | Today | Where |
| --- | --- | --- |
| Unit of work | One turn: `Kernel::run_turn(lease, TurnInput, cancel)` | `orrery-kernel/src/turn.rs:628` |
| Mid-turn input | None. A second submit fails with `BranchBusy` | `orrery-session/src/lease.rs:206-219` |
| Queue | Inside ratatui only | `clients/ratatui/src/app.rs:107, 619-630` |
| `turn.end` verdict | Discarded | `turn.rs:722` |
| Interceptors, lifecycle | Built, but `with_interceptors` / `with_lifecycle` are called only in tests | `turn.rs:514, 521` |
| Budget | Before each pass and each tool dispatch; `max_turns` counts passes, default 16 | `turn.rs:841, 1091, 430` |
| Stop values | `Completed`, `StoppedByBudget`, `Cancelled`, `NeedsLogin`, `Failed` | `turn.rs:236` |
| Control wire | `session.create`, `session.attach`, `turn.submit`, `turn.cancel`, `intent`, `ui.intent`, `consent.answer`, `command`, `query` | `orrery-proto/src/frame.rs:330-432` |
| Sub-agents | Real path `KernelSteps::agent` in the facade; the orchestrator's `spawn` and `TurnRunner` are unused | `orrery-harness/src/steps.rs:179-270` |
| Resume | None; plan 25 not started | `orrery-harness/src/build.rs:441` |
| Extension registration | `[provides]` static; only tools and providers checked; only tools cross RPC; no disposer; no state, actions or cross-extension calls; commands hard-coded | `orrery-host/src/host.rs:134`, `orrery-host-rpc/src/protocol.rs:99-107`, `orrery-cli/src/flows/commands.rs:53-85` |
| Per-extension config | None; a top-level `extensions = [...]` array | `orrery-config/src/discover.rs:20-64` |
| Pluggable policy | `PermissionHandler` (narrow-only) exists, used only in eval | `orrery-policy/src/handler.rs:37` |

## What we take from the DeepSeek harness, and what we do not

| dsh (`477b4f4`) | Here |
| --- | --- |
| `Agent` handle: `send`, `steer`, `followup`, `inject`, `cancel`, `whenIdle` (`packages/core/agent/src/runtime-types.ts:64`) | The Run and Agent APIs (0008 §5) |
| One inbox, two targets, `steer`/`followup`/`inject` as presets of `send` (`agent-loop/src/agent.ts:154-173`) | `steer` / `queue` / `inject` on one `send` with a target |
| Every inbox change is a durable `agent/inbox/spliced` event | `inbox.spliced` entry (0011 §3) |
| `agent/turn-stopping`: no verdict, listeners add input, the loop re-reads the inbox (`agent.ts:342-347`) | "Data decides" (0008 §1) |
| Outer drivers (`goal-round-driver` follows up on `agent/status: idle`) | Drivers and orchestrators are extensions (0009) |
| `interruptedTurnClosers` on resume | The cut-step repair (0011 §4) |
| `runMaintenance` between turns | Follow-up: compaction as run maintenance (not in this plan) |
| **Not taken:** the handle fused with its only loop (`ReactLoopAgent`) | The kernel owns the run; a driver is a separate contribution |
| **Not taken:** plugins with full Node authority | Out-of-process extensions with policy-issued tokens |
| **Not taken:** an uncapped Stop-hook loop (`hooks-claude-code/src/index.ts:275`) | The budget is checked on every step (invariant 6) |
| **Not taken:** async middleware that may replace anything at every point | Typed verdicts; I/O only at named exceptions |

---

## Risk review

### A. Moving `orrery-orchestrator` out of core

**What it is.** 1,964 lines: `step` (342), `workflow` (573), `subagent` (209),
`join` (68), `typecheck` (408), `budget` (122), `expr` (194). Pure logic, no
kernel dependency by design (`lib.rs:12-15`). Deps: `orrery-proto`,
`orrery-session` (published), `orrery-router` (unpublished; uses only
`RoleAgentDef` and `bind_scope`), `orrery-audit` (declared, unused). Tests: 29
plus 2 doctests in the crate, 6 end-to-end in `orrery-cli/tests/workflow.rs`.

**Who depends on it.** Two crates only:
- `orrery-harness`: `KernelSteps: StepExecutor` (`steps.rs:45, 177`) and
  `run_workflow` (`lib.rs:193-202`);
- `orrery-cli`: `orrery workflow check|run` (`cmd/workflow.rs:21`).

**Why move it.**
1. The product rule: the built-in harness has no shortcut a third party lacks
   (`plans/19`). A user's orchestrator must be able to do everything ours does,
   on the same APIs.
2. The user's direction (0009 §2): sub-agents are not a core feature.
3. It fixes a real gap. The real spawn path skips the role clamp; building the
   one core spawn path that the moved extension must use closes it.
4. It deletes dead code: `subagent::spawn` and `TurnRunner` have no caller.
5. It is small and already decoupled from the kernel.

**Why not, or not yet.**

| # | Risk | Severity | Mitigation |
| --- | --- | --- | --- |
| R1 | **deps-check rule 2**: an extension may depend only on `publish = true` core crates with a version (`xtask/src/deps_check.rs:243-260`). `orrery-router` and `orrery-audit` are unpublished | Medium | Drop the unused `orrery-audit` dep. Move `bind_scope` into core's spawn (it belongs there under invariant 13); `RoleAgentDef` goes with it into a published crate (`orrery-proto` or `orrery-ext-api`). Then the extension depends only on published crates |
| R2 | **Workflows need to run an agent step.** Today the facade's `KernelSteps` implements `StepExecutor` | Medium | Move only after step 3 below: the extension runs a step through core's `spawn` and a lock's `run`. No move before that API exists |
| R3 | **`orrery workflow` is a CLI command.** Extensions cannot add commands today | Low | Move after step 5 (extensions register commands). Same flags, output and exit codes; the 6 end-to-end tests are the gate |
| R4 | **Invariant 6 for workflow loops.** Today the cap is the orchestrator's own counter (`workflow.rs:408`, plan 11 amended); in an extension it is no longer core's | Medium | The run budget checks every agent step in core, so a workflow cannot outlive it whatever its counter does. `max_iterations` stays mandatory at load as a second, finer cap |
| R5 | **Loading.** Disk discovery skips `native` extensions (`orrery-harness/src/plan.rs:54-65`); until plan 20's T5, a native extension is linked by the facade | Low | The facade links it behind a cargo feature, as it does the other first-party extensions (the facade is allowed to, invariant 5). No change for users |
| R6 | **Losing tests in the move** | Low | The 29 + 2 + 6 tests move with it and must pass unchanged before the old crate is deleted |
| R7 | **Docs that name it as core** (`plans/00-overview.md:75, 90`, `plans/19:97`, `architecture.md` §4.10) | Low | Amended in the same change |

**Verdict: go, with an order.** The move is low to medium risk and removes a
shortcut and an invariant gap. It is **not** safe to do first: it must follow
core spawn (step 3) and extension commands (step 5).

**Go/no-go criteria**, all required:
- [ ] `cargo xtask deps-check` passes with the crate under `extensions/`.
- [ ] The extension depends on no unpublished core crate.
- [ ] All 29 unit tests, 2 doctests and 6 CLI end-to-end tests pass unchanged.
- [ ] `orrery workflow check|run` behaves the same: output snapshot
      `tests/snapshots/workflow-run.txt`, exit codes.
- [ ] A spawn through the extension with a narrower role is clamped (the
      invariant 8 test that fails today).
- [ ] A workflow whose gate never passes stops at the run budget even with
      `max_iterations` set high.

### B. Many agents at once

| # | Risk | Severity | Mitigation |
| --- | --- | --- | --- |
| B1 | **Cost runs away** through fan-out or recursion | High | Depth, children, concurrent and total limits; subtree budget shares; config caps stop the run (0011 §1) |
| B2 | **Agents wait on each other forever** | High | One wait-for graph per run; cycles fail loudly; every wait has a timeout (0011 §2) |
| B3 | **Idle agents cost money** | Medium | Waiting suspends the driver (no model calls); idle agents park (0011 §2) |
| B4 | **One session, many writers.** 0006 has one writer lease per session; many agents append at once | Medium | Agents run in one host process; appends go through the session's single writer, serialised in memory, one entry per transaction. Measured in step 6 with 8 agents |
| B5 | **Event volume floods clients** (every message, status, lock) | Medium | Coordination entries are compact; clients get a projected agents view, not raw entries; invariant 9 (rendering never back-pressures) holds |
| B6 | **Resume repeats a side effect** | High | A tool call cut mid-flight is never re-run (0011 §4) |
| B7 | **An extension's hold is lost on resume** (a process that died) | Medium | The extension's resume hook reattaches or reports it lost; the run never waits on a hold nobody owns |
| B8 | **IPC cost** when routers, drivers and actions are out of process (plan 20's T1 is unmeasured) | Medium | Measure first (T1). Routers are called per message; if the measured cost is too high, a router may declare itself pure and run in-process as WASM |
| B9 | **Two agents edit the same file** | Medium | `claim` / `release`; a clash is refused before the second edit, naming the holder |
| B10 | **Budget races** between concurrent children | Low | Shares are reserved at spawn and charged atomically; overspend of one step is possible and bounded by `max_output_tokens` |

### C. Rewriting the kernel's loop

| # | Risk | Severity | Mitigation |
| --- | --- | --- | --- |
| C1 | Regressions in today's single-agent turn | High | Step 2 keeps `loop_until_done` as the default driver's body; every existing kernel and harness test passes before anything new is added |
| C2 | The wire changes under existing clients | Medium | `turn.submit` and `turn.cancel` stay as aliases of `run.send{target: queue}` and `run.cancel` for one release |
| C3 | Plan 25 slips, and resume has nothing to build on | Medium | Steps 2–5 do not need it; only step 6 does |

---

## How it is built

> **Amended by [decision 0014](../decisions/0014-core-mechanisms-extensions-shapes.md) and [plan 29](29-agent-mechanisms-and-shapes.md):** step 3's tree is lineage plus coordination; step 6's restore becomes an extension's choice through `on_resume`.

Each step ends with its tests written and passing, run in **both modes** of the
binary (bare `orrery` driven through ConPTY, and `orrery run -p` with `--json`,
plus `serve` + `attach` where the step reaches the wire), with the fixture
provider — no paid API.

0. **Docs.** Decisions 0008–0011, this plan, `vision.md` (§2, invariant 13,
   index, Q1), amend notes in `architecture.md` §4.6, §4.7, §4.10 and plans
   05, 06, 11.
1. **Prerequisite: plan 25, steps 1–5** (entry model, projections, SQLite v2,
   writer lease, kernel and host write entries). Not re-planned here.
2. **A run, one agent.**
   - `Run` in `orrery-kernel`: inbox with `steer`/`queue`/`inject`, holds, the
     completion rule, `StopReason` (0008 §1) replacing `TurnOutcome` at the
     facade.
   - A `Driver` contribution; the default driver is today's
     `loop_until_done`. Settle 0009 q3 (what a driver may decide) here.
   - `turn.end`'s verdict removed; listeners add input.
   - Wire: `run.send{target}`, `run.cancel`, `run.status`; the old requests as
     aliases. The ratatui queue moves into the host.
   - Tests: steer lands in the next pass; inject does not wake; queue waits
     for the task; a listener that always steers stops at the budget; the
     aliases; the TUI steers while busy; `orrery run -p --json` prints the stop
     reason.
3. **The agent tree in core.**
   - `AgentRegistry`, `spawn(spec)` with grant, limit and budget narrowing and
     `bind_scope` (invariants 8, 13); `LimitExceeded`.
   - Availability, locks with FIFO waiters and timeouts, the wait-for graph,
     messaging with the default router and the `router` contribution.
   - Suspend on wait, park on idle, cascade on cancel, stall escalation.
   - `KernelSteps::agent` replaced by core spawn.
   - Tests: narrowing properties, a lock cycle fails naming it, cascade,
     fan-out limits, parked agents wake on a message, the invariant 8 test.
4. **Internal agent tools** (0008 §4), the `agent_tools` prompt section and a
   generated reference, with a fixture per tool.
5. **Extensions register at runtime** (0010).
   - `[extensions.<id>]` tables (and the array, with a warning, for one
     release).
   - `ExtCtx` registries returning disposers; `state` (private, shared);
     `actions` (private, exposed) with `call_action` and extension-to-extension
     calls; commands open to extensions.
   - The RPC protocol and `NativeExtension` carry every kind (plan 20's T3).
   - `orrery ext show`.
   - Tests: per kind, register and unload; the file alone reproduces what a
     flow did (0003); a bad key and a bad argument fail with their names; the
     theme example end to end in the TUI and over `--json`.
6. **Run entries and resume** (0011 §3–4) on plan 25's log.
   - Tests: kill a run with three agents (one idle, one mid-step, one mid tool
     call) and resume it; each row of 0011 §4 holds; 8 agents appending at once
     (B4).
7. **Sub-agents and workflows as extensions.**
   - `orrery-ext-subagents`: a `spawn_agents` tool, argument resolution and
     caps (0010 §6), its Tier 2 UI.
   - `orrery-orchestrator` moves to `extensions/` when risk review A's
     go/no-go criteria all pass.
8. **Clients.** The agents view, waiting, parked, stalled and queued states in
   every client, with conformance fixtures; checked in the running TUI.
9. **Verify.** Both modes, every step's tests, `cargo xtask deps-check`,
   clippy, the conformance suite.

**Follow-ups, not in this plan:** a `hooks.json` bridge extension (Claude Code
and Codex hooks, as dsh's `packages/hooks`); compaction as run maintenance;
overriding a cap through a permission prompt (0010 q3).

## Open questions

Collected from the decisions; each is answered there, not here.

- 0008: messaging across runs; the main agent `open` or `focused`; sibling
  messages and invariant 7; blackboard and claims in core; is a denial fatal.
- 0009: permission enforcement; async gates; the driver's contract.
- 0010: `[requires]` static or at runtime; registering after `activate`; cap
  overrides; actions as the one primitive; "plugin" vs "extension".
- 0011: resume automatic or chosen; idle timeout; detached agents; default
  limits.

## State

Built, 2026-09-26. Every step below landed with its tests, run in both modes
(the TUI through ConPTY, and `run -p` / `--json` / `serve` + `run.send`), with
the fixture provider. The answers the build took to the decisions' open
questions are decision [0012](../decisions/0012-open-questions-as-built.md).

| Step | Where | Tests |
| --- | --- | --- |
| 1 · plan 25, as far as resume needs | the entry log beside the turn tree (`orrery-session` `entry.rs`, SQLite schema v2 `entries`), the writer lease (`writers`, pid + heartbeat, never taken from a live holder), the kernel and host writing run, agent, inbox, claim and extension-state entries | `orrery-ext-session-sqlite/tests/entries.rs` |
| 2 · a run, one agent | `orrery-kernel` `run.rs` (`Inbox`, `Hold`, `Kernel::run`, `Driver`), `RunStop` in `orrery-proto`, `run.send` on the wire, `TurnMeta.steerable`, the `orrery.steer` surface, steering in ratatui and ink | `orrery-harness/tests/run.rs`, `orrery-cli/tests/serve.rs`, ratatui and ink fullscreen tests |
| 3 · the agent tree in core | new crate `orrery-agents`: spawn with narrowing (tools via `orrery_proto::covers`, grant via `bind_scope`), availability, locks, the wait-for graph, routers, park, stall, cascade | `orrery-harness/tests/agents.rs` |
| 4 · internal agent tools | `orrery-agents` `tools.rs`, offered only where they apply; `{{agent_tools}}`; the generated `docs/reference/agent-tools.md` | `each_internal_tool_does_what_it_says`, `the_reference_doc_matches_the_code` |
| 5 · extensions register at runtime | `orrery-ext-api` `offer.rs` (`ExtCtx`: state, actions, commands, drivers, routers, policies, prompt sections, agent definitions, each with a disposer), `[extensions.<id>]`, `orrery ext show`, RPC `offers` + `action/call` + `state/*`, the Node SDK; the `theme` worked example | `offer` unit tests, `orrery-cli/tests/offers.rs`, `orrery-host-rpc/tests/offers.rs`, `orrery-harness/tests/offers_wired.rs` |
| 6 · run entries and resume | `orrery-harness` `resume.rs` (`--continue`, `--resume`, the plan, the cut-call repair), `Agents::restore` | `orrery-harness/tests/resume.rs`, `orrery-cli/tests/resume.rs` |
| 7 · sub-agents and workflows as extensions | `orrery-ext-subagents` (`spawn_agents`, argument resolution, caps that stop the run); `orrery-orchestrator` moved to `extensions/` and reached by id as a `WorkflowEngine` | `orrery-cli/tests/subagents.rs`, `orrery-cli/tests/workflow.rs` (all six unchanged, plus the budget criterion), `roles_bound.rs` |
| 8 · clients | the agents panel (L2·14) in the dock, host-declared; the dock takes keys only when it asks; conformance fixture `ui-agents` in every client | `ui-agents.jsonl`, ratatui snapshot, ink fullscreen test, `agents_panel` |
| 9 · verify | `cargo xtask deps-check`, clippy `-D warnings` on every touched crate and target | — |

Risk review A's go/no-go, as checked: deps-check passes with the crate under
`extensions/`; it names only published core crates (`orrery-proto`,
`orrery-session`, `orrery-ext-api`); its 29 tests and 2 doctests and the six
CLI tests pass unchanged; `orrery workflow` output and exit codes are the
same; the invariant 8 clamp holds on the real path; a loop with a huge cap
stops at the budget. The facade's "wires, never encodes" rule (plan 19) also
holds: the engine is found by id.

**Not built, and why:**

- **Plan 25 beyond resume** — the v2 trait and schema rewrite, moving the
  database to `~/.orrery/sessions` and migrating v1, FTS search, blobs, the
  paged client window, and recording `model.message` / `command` entries. The
  turn tree still holds what the model saw; the entry log holds the rest.
  A continued session does not yet draw its earlier conversation.
- **Async gates** (0012 open question 1), **the run blackboard** (2),
  **a UI-element registry for extensions** (Tier 2 elements still go through
  surfaces; *decided by [0039](../decisions/0039-extensions-provide-elements.md), built in [plan 36](36-clients-are-extensions.md)*), **tokens per agent** in the panel (shown as `—`).
- Three `clients/ink` conformance cases fail independently of this plan (the
  `@getorrery/cells` import against the third-party proof, `cancel-midturn`).
