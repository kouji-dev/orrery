# Plan 40 · Extension API additions (decisions 0073–0084)

**Goal.** Build decisions [0073](../decisions/0073-the-context-api-lists-every-call.md)–[0084](../decisions/0084-mcp-a-replaceable-connector.md):
an extension (Rust or TS, out of process) reaches the run, models, the session, five kernel
points, the tool offer, the person and MCP through the host, under one context API, with limits
in `config.toml`. Every part keeps a core default that costs nothing.
**Covers.** Decisions 0073–0084. Shapes: [`research/extension-api-additions.md`](../research/extension-api-additions.md)
(the decisions win where they differ).

## Constraints

- Names exactly as the decisions spell them. Wire `area/verb`, context API `area.verb`.
- Additive only (invariant 10): new wire fields are `Option` / `#[serde(default)]`.
- Defaults cost nothing: with no extension, no new round trip on a pass or a tool call.
- Every new call: `context-api.json` first, then Rust SDK + `@getorrery/ext` + binding test +
  `docs-site/extend` page + fixture (0073).
- Visible changes (0076, 0083) move the mockups and every client in the same wave.
- Interactive and non-interactive: each feature has a test in both modes or says why one mode
  refuses.
- Builds to the shared target (`node ~/.claude/scripts/cargo-shared-target.mjs --check`), `-j 6`.
- Sub-agents: own their files only, compile tests (`cargo check --tests`, `tsc`), never run them.
  The main agent runs tests at the end of each wave, one runner at a time. No commits.

## Waves

### Wave 1 · contracts
- [x] **W1.1 Wire contracts** — `orrery-ext-api` `wire.rs`, `events.rs`, new `intercept.rs` /
  `context.rs` (types), `lib.rs`; `harness/protocol/context-api.json`. Every constant, param and
  reply of 0073–0084; `CallAt` and `at` on host calls; `EventKind` `#[non_exhaustive]` + 4 kinds;
  `OffersWire.subscribes` / `rules`; `HookWire.phase` / `mode` / `filter`. Types only.
- [x] **W1.2 Proto and session** — `orrery-proto` (`Origin`, `Via`, aspects `model`, `run.send`,
  `session.read`, `session.write`, `intercept`), `orrery-session` (`by` on User/Assistant,
  entries `context.edit`, `ext.message`, `ext.call`; `ext.message` in the model context). Fixes
  every construction site the new field breaks.
- [x] **W1.3 Limits** — `orrery-config` `[limits]` (0077): parse, validate, defaults, accessor;
  `docs-site/reference/config-keys.md`.
- [x] **W1.4 SDK parity for existing calls** — `@getorrery/ext` `agents.spawn`, `agents.join`,
  `person.ask`, `config.get`; binding tests (TS and `orrery-ext-sdk`) that read `context-api.json`.

### Wave 2 · seams
- [x] **W2.1 Registry** — `orrery-ext-api/src/offer.rs`: `ExtCtx` registrations for interceptor,
  context builder, context section, memory, compactor, tool selector, MCP connector, driver over
  the wire; host-service facades (run, model, session, tools, ui, timers) the harness fills.
- [x] **W2.2 Kernel** — `orrery-kernel`: `ContextBuilder` (default `KernelContext`), builder edits
  applied after the breakpoint and recorded, the async remote stage at the five points,
  `CompactPlan.focus` / `instructions`, `SummaryCompactor`, summariser prompt replaces base.
- [x] **W2.3 Tools** — `orrery-tools`: per-session hides, `ToolSelector` seam, core tools
  `tools.search`, `context.compact`, `memory.save` / `search` / `forget` (offered only when bound).
- [x] **W2.4 AG-UI** — `orrery-agui`: `SUBAGENT_STARTED` / `FINISHED`, `subagentRunId`, origin on
  the user-message event.
- [x] **W2.5 MCP** — `orrery-mcp` + its config: HTTP/SSE, OAuth (host-held tokens), prompts as
  commands, resources, metadata cache, `deferred`, connector seam.

### Wave 3 · host and SDKs
- [x] **W3.1 Guest → host** — `orrery-host-rpc/src/broker_bridge.rs`: `session/*`, `model/*`,
  `run/*`, `tools/*`, `ui/*`, `timer/*` handlers over the W2.1 facades.
- [x] **W3.2 Host → guest** — `orrery-host-rpc` `runtime.rs`, `node.rs`, `supervisor.rs`: Rpc
  driver, interceptors, builder, section, memory, compactor, selector, connector; deadlines and
  caps from `[limits]`; timers; eager start of declared subscribers; `at` on calls.
- [x] **W3.3 Harness** — `orrery-harness`: fill the facades (inbox, provider with fallback,
  session, UI document), publish the bus kinds, config selections, register interceptors.
- [x] **W3.4 Rust SDK** — `orrery-ext-sdk`: every new call and hook.
- [x] **W3.5 TS SDK** — `@getorrery/ext`: every new call and hook.

- [x] **W3.6 Follow-ups** — Omit drops a call and its result together; `effort` on the model
  request; live `model/event` streaming; ask `form` / `many` end to end; segment `parent_call`,
  a sub-agent's own branch in `at`; `shown` stored; `[requires] model`; SDK `subscribes`, `at`
  on `model/complete`, unregister reaches the host.

### Wave 4 · clients, docs, proof
- [x] **W4.0 UI contract and CLI** — notice, `ext_status`, ask kinds and the extension segment
  as Tier 1 shapes with conformance fixtures; the CLI fills `UiPort` / `RunPort`, person input,
  eager start, MCP prompts as commands, `[[provides.keys]]` and `[keys]`.
- [x] **W4.1 ratatui** — ext segments, ask kinds, notify, status, keys.
- [x] **W4.2 Ink + `@getorrery/client`** — the same.
- [x] **W4.3 ADE, `@getorrery/chat`, cloud web** — the same.
- [x] **W4.4 Mockups and docs** — `design/` (+ canvas), `docs-site/extend/*`, reference pages.
- [x] **W4.5 Proof** — an example extension per runtime using every call; conformance fixtures;
  `serve` + `run -p` + ConPTY tests.

## Done when

- Every box above is ticked and the specs each wave wrote pass.
- An example Rust extension and an example TS extension each: call a model, send input, read and
  append to the session, intercept a tool, contribute a context section, set a timer, ask the
  person — in `run -p --json` and in the TUI.
- `context-api.json` lists every call; both binding tests pass.
- `node scripts/site/build-docs.mjs` passes.

## State

Started 2026-10-26. **Done 2026-10-26**: every wave's specs pass, and the proof runs —
`orrery-cli/tests/ext_every_call.rs` (Node and Rust examples under `run -p --json` and `serve`)
and `tests/conpty/ext_every_call.py` (the TUI at 80 and 40 columns, both runtimes).

- The default summariser compactor is on for every session (decision 0080), so
  `context.compact` is offered to every model.
- With no screen, `ui.notify` reaches `--json` as `CUSTOM orrery.notice` (decision 0083 §2).
- Interceptors and intercept rules register only with `intercept` under `[requires]`; without
  it each is a load problem and the rest of the extension loads (decision 0081).
- A call a gate or rule denies makes `orrery run` exit 4, as any policy denial does.
- Client conventions every client follows (decision 0042, ours to declare): a multiline answer
  sends on Enter, Shift+Enter or Alt+Enter adds a line; choose-many ticks with Space; status
  segments read `<ext> · <text>`, two spaces apart, after the host's footer, and the idle hint
  shrinks to `? keys` (then bound keys, `ctrl+g git: commit`) to make room; Esc on an empty,
  idle prompt dismisses the newest notice; notices expire on the client's clock.

Open, recorded where they live (`shortcut:` in the code):
- `session.append` during a turn lands when the turn lets go; the model sees it from the next
  turn, and the id answered is a placeholder.
- A sub-agent restored on resume uses the session's effort, not its own.
- Two identical intercept rules share one name, so removing one removes both on the host.
- The compactor and MCP-call deadlines are fixed at 120 s, not `[limits]` keys.
- kouji-ui: `kj-toast` is unstyled outside its viewport, so `@getorrery/chat` styles notices
  locally — needs a kouji-ui change (not made: kouji-ui changes wait for the user).
