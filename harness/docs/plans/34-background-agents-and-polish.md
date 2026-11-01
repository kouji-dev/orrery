# 34 · Sub-agents in the background, tool timeouts, switcher states, no flashing

**Goal.** "In a sub-agent, get the top 3 directories": main spawns one
sub-agent and answers at once; the person keeps talking to main; the
sub-agent's shell call runs as long as it needs (up to 5 minutes); it
reports, and main relays the answer in a new turn. The switcher shows
`sub-1` while it runs, green when done while its view is open, and drops it
when the person leaves. Nothing flashes.

**Covers.** Decisions [0032](../decisions/0032-sub-agents-fire-and-forget.md),
[0033](../decisions/0033-view-switcher-states.md); session `01a0e919`
(2026-09-28). Follows plan 33.

---

## Impact check

| Touches | Holds? |
| --- | --- |
| Invariant 1 — capability rule | Holds. The extension API to inspect/message/stop children goes through core's checks |
| Invariant 2 — communication | Holds. A child's report is input to its producer; view leave is an intent |
| Invariant 6 — every loop terminates | Holds. A sub-agent keeps its cap (16 turns); a report starting a new producer turn is one run per report, main unbounded per 0029 |
| Invariant 9 — no backpressure | Holds. Hiding the cursor is part of the frame |
| Invariant 10 — extension API stable | Holds. Additive context methods |
| Invariant 12 — chrome is the host's | Holds. Switcher states are host-declared with a fixture |
| Invariant 13 — lineage | Holds. Reports route by lineage |
| Decision 0003 — config is the setup | `[budget] toolTimeoutMs` |

**UX.** After a spawn, main says it started the agent and the input is free.
When the report lands while idle, a new main turn appears (`sub-1 finished ·
…` then main's answer). While busy, it joins the running turn. Switcher: see
decision 0033 §2; at 40 columns entries shorten to their first 8 characters.
No colour: `✓ ✗ ■ ›`.

**DX.** `ctx.agents()` in the extension context (Rust and Node): `children()`,
`inspect(id)`, `message(id, text)`, `stop(id)`. `[budget] toolTimeoutMs` with
a file-and-line error when misspelt.

**Both modes.** Interactive: ratatui and Ink via ConPTY. Non-interactive:
`run -p --json` (a report arriving after main's turn ended keeps the run open
until every child has reported, then ends), `serve` + json client.

---

## Parts — one agent each

### A · Timeouts, briefs, reports (0032 §3–§5)

1. Tool wall clock default 300 s (`KernelConfig` tool budget); `timeout_ms`
   may shorten or lengthen; `[budget] toolTimeoutMs`; the bash description
   and the timeout message updated.
2. Brief prompts (core default, `subagents`, `agents`): state a budget only
   when the producer asked for one.
3. Report: no text → last tool outputs as found-so-far (trimmed); list
   still-running processes the agent started (id, log).
4. Tests: kernel/tool default, config key, brief prompt contains the rule,
   report fallback and process list, `run -p` with a slow fixture command.

### B · Fire-and-forget (0032 §1–§2)

1. Spawn returns at once; producer's turn ends normally.
2. A child's outcome to an idle producer starts a new producer run (main: a
   new host turn, visible in the thread); to a busy one, joins as input.
3. `wait_for` optional; spawn tool results and the subagents prompt say so.
4. Extension context: `agents()` — children, inspect, message, stop (Rust
   `orrery-ext-api` ctx + Node SDK).
5. `run -p`: stays until every child has reported and main answered, then
   ends.
6. Tests: harness (idle producer woken by report; busy producer gets it as
   input; no wait by default), ext-api/Node SDK tests, CLI both modes,
   ConPTY (person talks to main while sub-agent runs).

### C · Switcher states (0033 §1–§2)

1. Host: switcher lists main, running agents and the open view; leaving a
   finished agent's view removes it; entries carry state.
2. Both clients: colours and mono glyphs; header uses the same state.
3. Conformance fixture `ui-view-switcher-states.jsonl`; snapshots.
4. Tests: host, both clients, ConPTY.

### D · No flashing cursor (0033 §3)

1. ratatui: hide the cursor before each frame, show it at the caret after;
   synchronized update (`BeginSynchronizedUpdate`) where supported.
2. Ink: the same (hide during render; place and show at the caret).
3. Test: capture a frame's raw bytes in both clients; the cursor is hidden
   before the first cell write and shown only at the caret. ConPTY check
   with the spinning logo and a running agent.

### E · Verify

Clippy `-D warnings`, `deps-check`, checklists, `LOG.md`, a fixture replay of
session `01a0e919` in both TUIs; the Gemini run by the user.

## Order

A, B, C, D in parallel. B owns `orrery-agents` routing and the harness run
path; A owns `report.rs`, the kernel tool budget and the prompts. C owns the
switcher in host and clients; D owns the terminal/draw loop in both clients.

## State

| Part | Step | State |
| --- | --- | --- |
| A | 1 · Tool wall clock | Done: `orrery_kernel::DEFAULT_TOOL_TIMEOUT_MS` = 300 000, `KernelConfig::default().tool_budget` and `orrery_harness::default_tool_budget()` use it; `[budget] toolTimeoutMs` read in `orrery-harness/src/config.rs` (bare or under a profile), validated in `orrery-config/src/validate.rs` (`RUN_BUDGET_KEYS`; a typo names file, line and keys; an agent's `budget = {}` keeps `BUDGET_KEYS`); `timeout_ms` is no longer clamped to the call's clock — `orrery-harness/src/broker.rs` `spawn` and `builtin.bash` take it as asked; bash description ("5 minutes unless configured … shorten or lengthen") and timeout message ("call it again with a larger `timeout_ms` (e.g. 2× the window)") updated. A Node extension call is still bounded by the call's clock (`orrery-host-rpc/src/node.rs`) |
| A | 2 · Brief prompts | Done: `orrery_agents::DEFAULT_BRIEF_PROMPT`, `orrery-ext-subagents/prompts/brief.md`, `orrery-ext-agents/prompts/brief.md` — a `budget:` line only when the task or the spawn call asked for a limit; never pick one |
| A | 3 · Report | Done: `orrery-agents/src/report.rs` — `Look.outputs` keeps the last 3 tool outputs (400 chars each, head … tail); `Look::found()` = last message, else `it wrote no message; its last tool output: …`, used by `ended` and `digest`; `AgentOutcome.processes` (`LeftRunning {id, command, log}`) and a `still running (read the log with builtin.read, stop it with tasks.stop): …` line. `Tasks` records which agent started a process (`Entry.by`), `Tasks::left_running(agent)`; `Tasks::attach` hands itself to `Agents`, and `finished` fills `processes` |
| A | 4 · Tests | Done: `orrery-kernel` `tool_budget_tests`; `orrery-config` `the_budget_table_takes_tool_timeout_ms_and_names_a_typo`; `orrery-harness` `config::tests::tool_timeout_is_five_minutes_unless_the_file_says`; `orrery-ext-tools-builtin/tests/tools.rs` `bash_timeout_ms_may_lengthen_the_call_wall_clock` (+ the timeout hint); `brief_prompt.rs` in `orrery-agents`, `orrery-ext-subagents`, `orrery-ext-agents`; `report::tests` `no_message_reports_the_last_tool_outputs_trimmed`, `a_report_lists_the_processes_left_running`; `tasks::tests::left_running_is_what_an_agent_started_that_still_runs`; `orrery-cli/tests/shell.rs` `tool_timeout_comes_from_config_and_timeout_ms_may_lengthen_it` (`run -p --json`: `toolTimeoutMs = 1500` times a call out at 1.5 s, `timeout_ms: 30000` outlives it, a typo fails at load). Interactive (ConPTY) not driven for part A: the TUI runs the same kernel/broker path |
| B | 1 · Spawn returns | Done: main's run is no longer held by its children (`orrery-agents` `start_when`: a hold only for a sub-agent producer, which reports once for its subtree); the tree outlives main's run — `begin_run` rejoins it (main rebound, what reached it while idle queued), `end_run` / `end_main_run(&inbox)` leave main idle and end the tree only when nothing works, nobody is joined and nothing is on its way (`close_if_settled`); `stop_run` cancels every agent and ends it once they have. Main's children still hang from the run token they were spawned in (Esc on that run cascades, invariant 13) |
| B | 2 · Report routing | Done: `finished` — a producer with a run going gets the outcome as `SendTarget::Steer` (joins its turn; `wait_for` still withdraws it, once); an idle sub-agent is woken with it (`start_if_idle`); an idle main gets it through `Agents::set_main_waker` (`Wake {from, headline, text}`), routed under the lock that marks the child done so the tree cannot end in between; no waker → queued for main's next run. A cancel nobody named (a cascade, Esc's close, the session closing) wakes nobody; `tasks.stop` names itself (`a stop from the task list`). Messages to an idle main from an agent (`send_message`, `escalate`) wake it the same way. `AgentEvent::Reported {from, to, headline, woke}`, on the bus as `agent reported`. Host: `KernelControl` installs the waker — joins a run just starting, else `start_led` (no echo; `Session::submit_led` opens the turn with the note `sub-1 finished · completed`); a joined report is a note in the running turn (`session.rs` event loop) |
| B | 3 · wait_for optional | Done: `spawn_agents` description and result (in the background, reports back on its own, `wait_for` only if you cannot go on); core's `wait_for` description says it is optional (`docs/reference/agent-tools.md` regenerated). **Not changed:** `agents.spawn` stays attached per decision 0021 (a person's command and a model's call alike): making it background needs a decision amending 0021/0025 |
| B | 4 · ctx.agents() | Done: `context-api.json` `agents.children` · `agents.inspect` · `agents.message` · `agents.stop` (extension only); Rust `ExtCtx::agents()` → `AgentsHandle::{children, inspect, message, stop}` — core's check: only agents the extension spawned, else refused naming its own; `AgentsFacade::{inspect, message, stop}` implemented by the harness's `TreeFacade` (`Agents::inspect`, `send` as `ext:<id>` through router/availability/log, `cancel_by`); RPC `agents/children` · `agents/inspect` · `agents/message` · `agents/stop` (`orrery-host-rpc` protocol + bridge, through the same handle); Node `ctx.agents` (`ext-sdk/src/ctx.mjs`, `types/index.d.ts` `Agents`, `AgentInfo`, `Inspection`); `docs/running-locally.md` |
| B | 5 · run -p | Done: `cmd/run.rs` `runs` — the prompt's run, then one run per `Wake` while `Agents::has_background()`; ends when every child reported and main answered, or when a run does not complete; usage summed; `HubFrames::runs` ends the `--json` frames after the last run |
| B | 6 · Tests | Done: `orrery-harness/tests/fire_and_forget.rs` (replay of `01a0e919`: `main_does_not_wait_and_the_report_wakes_it` — main's run ends with sub-1 busy, `hello` answered meanwhile, the report wakes main once, no `wait_for`, the tree ends; `a_busy_main_gets_the_report_in_its_run`); updated for 0032: `agents.rs` `a_child_runs_on_its_own_and_its_report_reaches_main`, `reports.rs` (the report is steered), `tasks.rs` `stopping_the_only_sub_agent_wakes_its_producer`; `orrery-ext-api/tests/context_api.rs` (the four calls, a refused other agent); `orrery-host-rpc/tests/offers.rs` `a_node_guest_reaches_its_own_agents_only` + the wire-name list; `ext-sdk/test/sdk.test.mjs` "ctx.agents lists, inspects, messages and stops"; `orrery-ext-subagents` `the_spawn_returns_at_once_and_says_they_report_back`; `orrery-cli/tests/background.rs` (`run -p --json` and plain; `serve` + `attach -p`, the report reaching main with no client). ConPTY, ratatui 100 colour / 40 mono: both paths (`LOG.md`) |
| C | 1 · Host | Done: `orrery-proto` `ViewState` (`running` · `done` · `failed` · `stopped`, `From<TaskState>`: exited → done; killed, lost, a budget stop → failed) and `NodeKind::Footer.view_states` (by name, absent when empty; `cargo xtask typegen`); `orrery-cli` `view::FooterFacts.view_states`; `Publisher::ui_tasks` keeps every agent's state (and a process's, by task id), `ui_views` lists `main`, the agents that run in the session's order, and the view on screen — a finished agent stays, in its place, only while its view is open; leaving it (`view_switch`) drops it; still in the tasks list and `agent_inspect` |
| C | 2 · Clients | Done: `orrery-cells` / `@getorrery/cells` `chrome::view_state` (class and mono glyph) and `switcher(views, view, states, cursor, w, m)`: running `i`, done `ok`, failed `er`, stopped `dd`; mono `name ✓` `name ✗` `name ■`; the open view `inv <hue>` / `›name`; the focused cursor underlined / `[name]`; under 64 columns names keep 8 characters (`SWITCHER_NARROW`), `‹ name ›  i/n` when even that does not fit. `agent_view_head` colours its state the same (mono: `done ✓`). `FooterView.view_states`, filled by ratatui (`App::view_states`) and Ink (`Screen.viewStates`). Paint, both clients: `inv` takes the hue it is given as its background (`inv ok` green), plain `inv` is ink as before |
| C | 3 · Conformance | Done: `ui-view-switcher-states.jsonl` (done while open stays; failed unseen leaves; a failed agent opened from the list; leaving drops it; stopped while open); `SCENARIO_COUNT` 31 in `orrery-client` and `@getorrery/client`; README row; ratatui snapshot `conformance__ui-view-switcher-states` (and `ui-agent-view`'s switcher row at 60 columns); Ink conformance snapshot |
| C | 4 · Tests | Done: `session.rs` `the_switcher_holds_what_runs_and_the_open_view_with_their_states` (+ the 0031 test updated: a finished agent not open is not listed); `orrery-cli/tests/serve.rs` `an_agents_view_follows_it_live_and_typing_steers_it` asserts the `view_states` entry; `chrome.rs` `view_switcher` (2), `agent.rs` `the_header_uses_the_switchers_state_and_colour`, `paint.rs` `inverse_keeps_its_hue`; `cells-ts/test/views.test.ts` (3); ratatui `fullscreen.rs` `the_switcher_draws_each_view_in_its_state` (ansi-16 cell colours, mono glyphs, the host dropping it); Ink `design.test.tsx` "draws each view in its state", "draws the ui-view-switcher-states conformance scenario". ConPTY, both clients, 100 colour and 40 mono: `/finder` → `views main · finder-1`; its view → open entry inverse (ink); it finishes while viewed → entry green behind (`57c98a`), header `done` green / `done ✓`, mono `›finder-1 ✓`; `↓ ↓ ← enter` → main, no switcher. The serve test's older assertion (the view's header reaching `done` before the json client leaves) fails in the shared tree while parts A/B are in flight — the TUI reaches `done` — and the switcher assertion before it passes |
| D | Root cause | Confirmed from raw bytes: ratatui wrote each frame's cells with the cursor still shown from the frame before (`?25h` at every frame's end, never a `?25l`), then showed it at the last cell before moving it to the caret; ConPTY capture of the old binary: 3072 cells and 171 moves written with the cursor visible |
| D | 1 · ratatui | Done: `terminal::draw_frame` — `?2026h` + `?25l` before the first cell, move to the caret, then `?25h`, then `?2026l`; no caret stays hidden; the steady block (0018) unchanged. `host.rs` draws through it |
| D | 2 · Ink | Done: `src/cursor.ts` `framed(stdout)` wraps every write in `?2026h ?25l … ?2026l`; the caret is painted, so the cursor is never shown until `leave()` gives it back |
| D | 3 · Tests | Done: `ratatui/tests/cursor.rs` (a writer-backed backend: every frame of a busy screen, no caret, and a proof the old path breaks the rule); `ink/test/cursor.test.tsx` (real Ink render loop on a TTY stdout mock). ConPTY (`/finder` running + banner): ratatui 0 cells/moves with the cursor visible mid-session (only the exit summary), 100 sync frames; Ink the same |
