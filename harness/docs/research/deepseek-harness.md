# DeepSeek Harness (`dsh`) — comparison with Orrery

**Source.** <https://github.com/deepseek-ai/deepseek-harness>, snapshot `477b4f4`
(2026-09-24). Developer preview, MIT, TypeScript, ~13.8k files.
**Scope.** Only the customization and plugin layer, and whether the agent loop
itself is customizable. Written 2026-09-25 as input to
[vision.md](../vision.md) Q1 (how the flow becomes user-definable) and Q2 (what
a harness is, as something you install).

## Short answer

Yes, the loop can be customized, but mostly by wrapping it rather than
replacing it. Everything in dsh is a [Cordis](https://github.com/cordiverse/cordis)
plugin, the loop included (`agent-loop`). It registers itself with
`ctx.agents.setFactory()`, and nothing else depends on it directly, so it can be
swapped in principle. In practice there is exactly one loop implementation in
the repo, and their "where new behavior goes" table has no row for replacing
it. Real loop customization happens through interception events around a fixed
turn/step machine, plus outer drivers that push input into the agent.

## How customization works

| Mechanism | What it does |
|---|---|
| **Profile** | An ordered stack of bundles plus the user's `cordis.patch.yml`. A patch targets a config row by id and replaces it, or inserts new rows. `dsh --dump-config` prints the full tree, and every row in it can be patched. |
| **Bundle** | Config rows plus the code they load. `dsh-base` is the built-in harness, written in the same format anyone else uses. |
| **Services and events** | Plugins provide `ctx.tools`, `ctx.llm`, `ctx.sessions` and so on. Other plugins find them by key (`inject`), never by import. Each event declares a dispatch mode: `emit`, `waterfall`, `parallel`, `serial` or `bail`. |
| **Reversible effects** | Every registration returns a disposer. When a plugin unloads, its registrations are undone, which is what makes hot reload work. |
| **Agent presets** | A per-session set of child plugins, so one session or subagent can have a different capability set. |
| **Self-extension** | `cordis_inspect_*` tools let the agent read the live API. "Creator mode" lets the agent write and install plugins, with approval, through Plugin Manager. |

Key docs in their repo: `docs/architecture.md`, `docs/cordis-primer.md`,
`docs/subsystems/core.md`, `packages/bundle/base/cordis.patch.yml`.

## How the loop can be changed

The turn/step skeleton is fixed. A **step** is one model request plus the tools
it calls; a **turn** is zero or more steps. Interception points (from
`docs/subsystems/core.md`):

- **`agent/pre-step`** (waterfall): reject a step, or rewrite the messages that
  enter it (`PreStepDecision = reject | enter(messages, startsRequestSeries?)`).
- **`agent/request`** (waterfall): swap the model or call config for each step.
- **`agent/request-error`** (waterfall): return `{kind:'retry'}` to take over
  recovery.
- **`llm/stream`**, and **`tools/pre-execute`, `tools/execute`,
  `tools/post-execute`**: wrap the model stream and the tool pipeline.
- **`agent/turn-stopping`** (serial, returns no verdict): a listener that wants
  to continue calls `agent.steer(...)`, and the loop re-reads its inbox. Listener
  order can't change the outcome.
- **`concludesTurn`** on a tool result ends the turn early.
- **`runMaintenance()`** runs non-turn work between turns (compaction and
  similar).
- **Outer drivers** are plugins that drive the agent from outside:
  - `goal-round-driver` auto-continues while a goal is active, capped by the
    goal's round limit.
  - The workflow engine (`ctx.workflowEngine`) runs model-written JS that
    orchestrates subagents.
  - `tool-ralph` and agent teams are further drivers of this kind.

## Compared with Orrery

| Axis | dsh | Orrery |
|---|---|---|
| Extensions | TypeScript, in-process, full Node authority | Any language, out of process, capability tokens |
| Security | Explicitly none. `SAFETY.md` says so, and their own note says the plugin vm "is not a security boundary". | Invariants 1 and 2: policy engine, broker, audit |
| Interceptors | Async middleware that may do I/O and replace anything | Typed verdicts, no I/O, and `deny` can only narrow |
| Loop | Swappable plugin in theory; wrapped by waterfalls in practice | Fixed kernel with 10 phases; Q1 is still open |
| Termination | Up to each driver (goal caps, and so on) | Invariant 6: the kernel enforces a cap on every loop |
| Config | YAML rows by id, layered patches, `!!js` expressions | `config.toml` keys ([decision 0003](../decisions/0003-config-is-the-setup.md)) |
| Session | Append-only log; model history is derived from it; a runtime check asserts every model request can be rebuilt from the log | [Decision 0006](../decisions/0006-session-event-thread.md) proposes the same log, without that check |
| UI | Client plugins and slots (web) | The host declares the whole UI tree; every client renders it ([decision 0002](../decisions/0002-declarative-ui-tree.md)) |

**Where they're ahead:** composition. Swapping any piece really is one patched
row. **Where we're ahead:** the boundary. They have no answer to "what may a
harness touch", and that is our invariants.

## Patterns worth taking

1. **A stable `Agent` interface separate from the loop implementation.**
   Everything codes against the agent handle: `send(msg, target, wakeup)`,
   `steer`, `followup`, `inject`, `cancel`, `whenIdle`, `runMaintenance`. The
   loop is just a factory behind it. This is the cleanest route to our Q1.
2. **One inbox with targets.** Input is aimed at either the next step or the
   next turn, with a wake flag. `steer`, `followup` and `inject` are presets of
   the single `send`, so there's one input path instead of several.
3. **"Data decides" at turn stop.** Listeners don't return verdicts; they add
   input and the loop re-reads its inbox. It's deterministic regardless of
   listener order, fits our "no I/O" interceptors, and keeps invariant 6
   enforceable.
4. **Outer loops as drivers, not loop modes.** "Plan, then act, then verify"
   becomes a driver that feeds the agent while the kernel keeps each step. Of
   our three Q1 candidates, this is the one that keeps every invariant.
5. **A harness is a bundle.** The profile is an ordered bundle list plus a patch
   by row id, and `--dump-config` shows everything. This is almost exactly our
   Q2, and it makes "the built-in harness is only the default assembly"
   literally true.
6. **Dispatch mode as part of an event's contract.** Each event is tagged
   (`@mode waterfall`, `serial`, and so on) and a generated catalog checks
   declarations against dispatch sites.
7. **"Model-visible means logged" as an enforced check.** Worth adding to
   decision 0006 as a test or runtime assertion.
8. **Hook bridges.** Existing Claude Code and Codex `hooks.json` files run
   unchanged (`packages/hooks`), which makes adoption cheap.
9. **Per-session plugin sets (presets).** Close to our roles, but at the level
   of which plugins load.

**Not worth copying:** full-authority in-process plugins (they would break
invariants 1 and 2), loop replacement with no boundary the kernel enforces, and
their scale of complexity (a 2.2 MB persistence schema, 330 KB of persistence
docs).

## Suggested answer to Q1

Keep the step machine as the kernel's boundary: policy, caps and the log.
Expose an agent interface with a targeted inbox. Let a **flow driver** extension
own the order of steps, which agent runs each step, and when the flow stops, by
sending intents through that interface. That covers "a harness that plans, then
acts, then verifies" without giving up any of the invariants.

Not decided. This is input for Q1 and Q2, not a decision.
