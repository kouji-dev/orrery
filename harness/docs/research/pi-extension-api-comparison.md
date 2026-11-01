# Pi's extension API against ours — what is missing

**Source.** Pi's extension contract, `packages/coding-agent/src/core/extensions/types.ts`
(2,308 lines) and `docs/extensions.md` in <https://github.com/earendil-works/pi>, fetched
2026-10-25. Six published packages read from their npm tarballs, without installing or running
them: `pi-web-access` 0.44.0, `pi-mcp-adapter` 6.0.0, `pi-goal-x` 0.34.0, `billion-context-pi`
0.1.83 (and the `billion-context` proxy 0.1.208), `context-mode` 1.0.169, `pi-memory` 0.4.2.
Our side read from this branch's code and decisions on the same day.
**Scope.** The extension surface those six packages use, set against what an Orrery extension can
reach today. Pi's plugins are a probe for missing APIs, **not** a list of things to port: none of
them is planned. The proposed answers, with their risks and open questions, are in
[`extension-api-additions.md`](extension-api-additions.md). Nothing here is a decision.

## Short answer

The harness is not ready to host extensions of that kind, but it is not far. Most of what is
missing already exists inside the kernel and is either:

- **not switched on in production** — the kernel is built with no compactor, no memory provider
  and no interceptors ([`orrery-harness/src/build.rs:845`](../../core/crates/orrery-harness/src/build.rs));
- **not reachable from a process extension** — since [decision 0066](../decisions/0066-every-extension-is-a-process.md)
  only tools, state, personas, prompt sections, views, policy and router hooks cross the wire;
- **not in the TypeScript SDK** — `@getorrery/ext` has no `agents.spawn`/`join` and no
  `person.ask`, and [`context-api.json`](../../protocol/context-api.json) lists 10 calls, so the
  parity tests of [decision 0016](../decisions/0016-one-context-api-every-runtime.md) never noticed.

About 25 API points are missing, in ten categories (§4).

## 1. How it was checked

- Pi: every `pi.on(...)` event, `pi.*` method, `ctx.*` field and `ctx.ui.*` call in the six
  packages, tallied from source and checked against `types.ts`.
- Ours: the wire methods in [`orrery-ext-api/src/wire.rs`](../../core/crates/orrery-ext-api/src/wire.rs),
  the registration surface in `offer.rs`, the kernel's phases, run loop and context assembly, the
  supervisor, `orrery-mcp`, `@getorrery/ext`, and decisions 0006, 0008, 0009, 0014, 0016, 0066, 0067
  with plans 12 and 39.

## 2. What the check corrected

A first, delegated pass got these wrong or missed them.

| Earlier claim | What is true | Evidence |
|---|---|---|
| "Extensions cannot stay resident" | An open `events/subscribe` or `state/watch` keeps a process from being parked. What is missing is a way to **start**: an extension starts only on first use, so a pure observer never gets to subscribe. | `orrery-host-rpc/src/broker_bridge.rs:381`, `supervisor.rs:840`; 0066 §2 |
| "The driver fires after a task, not a turn" | An Orrery *turn* is a Pi *agent run*. `Driver::after_task` runs after every completed turn — the boundary Pi's `agent_end` / `agent_before_settle` give goal loops. The gap is the wire: a driver is "code the host cannot call over the wire yet", so since plan 39 no extension can supply one. | `orrery-kernel/src/run.rs:482`; `orrery-ext-sdk/src/calls.rs:92` |
| "An extension never writes sessions" | 0066 §10 says *not except through the host*, and plan 39's "Later" plans a session API. Decision 0006 already names `ext.state` (never to the model) and `ext.message` (to the model) behind a `session.write` aspect. `ext.state` is recorded today; `ext.message` is not built. | `orrery-harness/src/build.rs:939`; 0006 §2 |
| "The kernel phases exist" | They do — ten typed phases — and production registers none. Production also has **no compactor**: with `NoCompactor` the kernel sends the newest turns that fit and says how many it left out; it never summarises. A "before compaction" hook would have nothing to hook. | `orrery-kernel/src/turn.rs:563`, `context.rs:184`; only tests call `with_interceptors`, `with_compactor`, `with_memory` |
| "There is no model call through the host" | `judge/complete` exists — the host picks the provider and model — but only while a `grader/grade` runs. | `wire.rs:102` |
| "context-mode rewrites the context" | It appends one message at the end, to keep the prompt cache. Only billion-context and goal-x rewrite. | `context-mode/build/adapters/pi/extension.js:658` |
| (missed) | Calls carry no session, turn or agent id (`tool/call` has call, tool, input, budget, caller). | `wire.rs:1127` |
| (missed) | The event bus has six kinds — run, agent, message, wait, lock, state — and `EventKind` is not `#[non_exhaustive]`. | `orrery-ext-api/src/events.rs` |
| (missed) | Prompt sections are joined into the system prompt once, at build: a section registered later never reaches the model. | `build.rs:838` |
| (missed) | MCP has an HTTP transport type, but no config key builds one; the docs say stdio only. No prompts, resources, sampling or elicitation. `[provides] mcp` parses and is not wired. | `orrery-mcp/src/transport.rs:96`; `docs-site/extend/mcp.md` |
| (missed) | Decision 0006's FTS5 session search is not built. The reference memory provider (`orrery-ext-memory-file`, plan 12) was deleted with plan 39. | `git log 6bdd9ed` |
| (missed) | `person/ask` takes `{question, choices}` only, and only from Rust. | `wire.rs:743` |

## 3. Same words, different units

| Pi | Orrery |
|---|---|
| turn — one model request and its tool calls | **pass** |
| agent run — `agent_start` … `agent_end` | **turn** |
| until `agent_settled` | **run** ([0008](../decisions/0008-run-and-agents.md) §1) |
| `deliverAs: steer / followUp / nextTurn` | `SendTarget::Steer / Queue / Inject` |
| `appendEntry` / `sendMessage` to the model | `ext.state` / `ext.message` (0006) |
| `createAgentSession` (an auditor) | `agents/spawn` |
| `registerFlag` | a config key ([0003](../decisions/0003-config-is-the-setup.md)) |
| `pi.events` | the run's event bus (0014 §5) |
| `ctx.executeTool` | `ext/call` |
| tool `details` / `renderResult` | surfaces (Tier 2) and elements |

## 4. The gaps, by category

"Missing API" is what an extension cannot ask for; "missing implementation" is what core must
build or switch on behind it.

| # | Category | Pi API the six use (users) | Ours today | Missing API | Missing implementation |
|---|---|---|---|---|---|
| A | Where a call runs, and what happened | `session_start/shutdown/tree`, `agent_start/end/settled`, `turn_start/end`, `tool_execution_start/end`, `session_compact`, `getSessionId`, `getContextUsage` (all six) | `events/subscribe` (6 kinds); no ids on calls | ids on every call; `session/info`; bus kinds for session, turn, tool, context; declared subscriptions | publish those events; start declared subscribers when a session opens |
| B | Changing the loop at a phase | `tool_call` (block, mutate input: 5 of 6), `tool_result` (replace: mcp, billion), `input` (transform, handle: mcp, memory, billion), `before_provider_request` (goal-x, billion) | 10 typed phases, sync, in-process, none registered; `policy/check` can only deny | interceptors from a process, per phase, with a filter | the async adapter at the host boundary (translation #1); registering interceptors in production |
| C | Context, memory, compaction | `context` (append: context-mode), `context_with_system` (filter: goal-x), `context` rewrite pipeline (billion), `before_agent_start {systemPrompt}` (memory, billion), `session_before_compact {cancel}` (billion) | the kernel's context assembly with a cache breakpoint; `MemoryRecall`; `Compactor`; `[provides] memory`; static prompt sections | a replaceable context builder; per-pass context sections; memory and compactor from a process; context usage | a default compactor; memory switched on; recording what a builder changed |
| D | Model calls | `modelRegistry.complete/streamSimple`, `getApiKey(AndHeaders)` (web-access ×20), `createAgentSession` (goal-x) | `judge/complete` (graders only); `agents/spawn` (Rust) | `model/complete`; TS `agents.spawn/join` | generalising `judge/complete`: model choice, budget, audit |
| E | Driving the run | `sendMessage {triggerTurn, deliverAs, display:false}` (web-access, goal-x, mcp, billion), `sendUserMessage`, continuation at `agent_settled`, `setTimeout` | the inbox (`SendTarget`, `InputSource::Extension`), holds, led turns, `Driver` (native only), one budget per run | `run/send` for an extension; the driver over the wire; timers; run status | how an extension's input shows; host-held timers |
| F | Session data | `appendEntry` (4 of 6), custom messages to the model, `getBranch/getEntries/getSessionId` | `ext.state`; `session/read` (graders only) | read the current branch; append `ext.message`; search | `ext.message`; the FTS5 index (0006) |
| G | Tools the model is offered | `setActiveTools/getAllTools` (web-access, mcp, goal-x), tool `exposure`, `reachesTools` | `ext/register`/`unregister`; the visible set | hide and show within the visible set; a replaceable tool selector | deferred tools and a search tool |
| H | Asking and telling the person | `ui.notify` (~250 calls), `select/confirm/input/editor`, `setStatus`, `setWidget`, `registerShortcut` | commands as tool calls; `person/ask` (Rust); surfaces; views; Tier 2 elements | notify; status; ask kinds; keys | drawing them in every client (UI contract) |
| I | MCP | built-in MCP plus the adapter: HTTP/SSE, OAuth, prompts as commands, resources, sampling, elicitation, deferred tools, lazy servers | core client, stdio, connect on first need, `mcp.<server>` ids behind policy | a replaceable connector; extension-declared servers | HTTP, SSE, OAuth, prompts, resources, sampling, elicitation |
| J | One API in every runtime | — | Rust SDK ahead of `@getorrery/ext`; parity file covers 10 calls | every call in `context-api.json` | binding tests, docs and fixtures per call |

### What each plugin would need

| Plugin | A | B | C | D | E | F | G | H | I |
|---|---|---|---|---|---|---|---|---|---|
| pi-web-access | ✓ | | | ✓ | ✓ | ✓ | opt | ✓ | |
| pi-mcp-adapter | ✓ | ✓ | | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| pi-goal-x | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | |
| billion-context | ✓ | ✓ | ✓ | | ✓ | ✓ | | ✓ | |
| context-mode | ✓ | ✓ | ✓ | | | ✓ | | ✓ | |
| pi-memory | ✓ | | ✓ | opt | | ✓ | | ✓ | |

Tools, network, programs, files, credentials, commands and state already cover the rest of all
six. context-mode is Elastic-2.0, not an open-source licence: an idea to learn from, not code to
copy.

## 5. Where we differ on purpose

Pi runs extensions in its own process with the user's permissions. Several of its patterns cannot
exist here, and should not:

| Pi | Why not here | Ours instead |
|---|---|---|
| `modelRegistry.getApiKey`, `getApiKeyAndHeaders` — an extension borrows a provider's key | invariant 2: extensions never hold a secret; 0066 open question 1 (b) | the host makes the model call (`model/complete`) or signs the request (`broker/fetchStream`) |
| `before_agent_start` returns a new `systemPrompt` every run | the stable prefix is cached; changing it per run re-bills the whole prompt ([`context.rs`](../../core/crates/orrery-kernel/src/context.rs), plan 12) | per-pass text after the cache breakpoint, recorded |
| `session_before_compact` returns `{cancel: true}` | invariant 8: a role has exactly one binding; a cancel races ours | the extension *is* the compactor, chosen in config |
| a handler returns `continue: true` | [0008](../decisions/0008-run-and-agents.md): "Data decides. Nothing returns continue" | input to the run, or a hold |
| `ctx.ui.custom`, `setWidget(factory)`, `setEditorComponent`, `setFooter`, `onTerminalInput`, `getEditorText` | invariant 12 and [0002](../decisions/0002-declarative-ui-tree.md): the host declares the UI; [0037](../decisions/0037-a-client-is-an-extension.md) §7: the terminal is a client's | surfaces, Tier 2 elements, `person/ask`, host-drawn notify and status |
| `pi.exec` with the user's whole environment | invariant 1, 0066 §5 | `broker/spawn` under a `spawn` grant |
| reading the session file from disk | 0066 §10 | the session API through the host |
| child `pi` processes as delegates | invariant 13: core owns the agent tree | `agents/spawn` |
| `registerFlag` | [0003](../decisions/0003-config-is-the-setup.md): configuration is the setup | `[extensions.<id>]` keys |

## 6. Conclusions

1. **The seams are there.** Phases, `Compactor`, `MemoryRecall`, `Driver`, the inbox with its
   three targets, holds, led turns, `ext.state`, `judge/complete` and `agents/spawn` cover most
   of what Pi's plugins do. What is missing is mostly wiring, a wire method, or an SDK call.
2. **Three things must be built, not only wired:** a default compactor (none runs today), an
   async path for interceptors from a process (the chain is sync by type), and the session API
   that plan 39 deferred.
3. **Decision 0009 already places these on the extension side.** Its split lists "system prompt
   and context sections, memory, compaction, hooks, providers, tools" as extension-owned, with the
   built-in harness as the default set. The work is to give each a core default and a declared
   override, not to move a boundary.
4. **Every gap needs a decision first.** The proposal for each, with the risks against earlier
   decisions, is in [`extension-api-additions.md`](extension-api-additions.md).
5. **Not checked:** Pi's `pi-tui` component API in detail, the context-mode MCP server's
   internals, qmd (pi-memory's search), and whether a node shares one extension process across
   sessions.
