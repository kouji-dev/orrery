# 33 · Agents that report, budgets that mean something, a view per agent

**Goal.** "Run a sub-agent that finds the top 3 folders" spawns one agent,
which runs working commands, and main gets its answer. Main has no budget
unless one is set; a sub-agent stops at 16 turns and says what it found. The
footer says `1 agent`; ↓ reaches it, Enter lists it, Enter again shows the
agent's own thread, and `main` in the footer goes back.

**Covers.** Decisions [0029](../decisions/0029-budgets-main-free-children-capped.md),
[0030](../decisions/0030-agents-always-report.md),
[0031](../decisions/0031-task-indicator-and-agent-views.md), and the faults
found in session `01a0e778` (2026-09-28). Follows plan 32.

---

## What session `01a0e778` showed

| Fault | Where | Part |
| --- | --- | --- |
| `bash` on Windows is `cmd /C`, and the command is escaped for the C runtime (`"` → `\"`): `echo "hello"` prints `\"hello\"`, `powershell -Command "…$x…"` reaches PowerShell as a string literal | `orrery-ext-tools-builtin/src/bash.rs`, the broker's spawn | A |
| Nothing tells the model the OS or the shell: it tries `du`, `ls` | the `bash` tool's description | A |
| A timeout is reported as `truncated, 0 bytes` | `bash.rs:56`; `proc.rs` sets `timed_out` | A |
| `tasks.list` gives no log or thread location; the model guessed a path | `orrery-agents/src/tasks.rs` | A |
| Main stopped at 16 turns: the kernel's default budget for every run | `orrery-kernel/src/turn.rs` `KernelConfig::default` | B |
| A child's turns are its own, not a share; no cost cap anywhere | `orrery-agents/src/lib.rs` `narrow` | B |
| `wait_for` said `idle`, not the report; the report sat in main's queue until the run ended | `orrery-agents` wait / inbox | C |
| A budget stop reported only `out of budget (Turns)` | `orrery-agents` finish report | C |

## Impact check

| Touches | Holds? |
| --- | --- |
| Invariant 1 — capability rule | Holds. Budgets and views grant nothing; steering an agent is an input to its inbox |
| Invariant 2 — communication | Holds. `view.switch`, focus moves and steering are intents |
| Invariant 6 — every loop terminates | **Amended by 0029**: sub-agents and flows keep a hard cap (16 turns by default, core's exit section appended); main is bounded by the person, the provider or a configured budget |
| Invariant 11 — denial is a value | Holds. Every agent outcome, a provider limit included, is a value |
| Invariant 12 — chrome is the host's | Holds. Indicator, list, view header, switcher and focus order are host-declared, with conformance fixtures |
| Invariant 13 — lineage | Holds. Views read the lineage; inspect reads, never changes it |
| Decision 0003 — config is the setup | `[budget] maxTurns` / `maxUsd` and `--max-turns` / `--budget`; `[extensions.subagents] maxTurns`, `maxUsd`, `checkInSecs` |

**UX.** Footer `2 agents · 1 background task` (hidden at 0); ↓ from the
input (last line, newest history) focuses it, drawn inverse or `›`; Enter
opens the list above the input; Enter on an agent swaps the thread for its
view with a header `dir-finder-1 · running · 3m · 8 turns`; the switcher
`main · dir-finder-1` sits in the footer; ←→ and Enter move between views;
the input's label names who typing goes to. A budget stop reads `stopped ·
16 turns (sub-agent default) · found so far: …`. A provider limit reads
`rate-limited by gemini · retried 3× · try again in 40s`. At 40 columns the
indicator shortens to `2a · 1bg` and the switcher shows the current view and
`‹ ›`. No colour: `›` marks focus, state words replace glyphs.

**DX.** `SpawnRequest.max_turns` / `max_usd`; the brief may return them;
`agent_inspect` is a tool with a schema; `view.switch` is one intent. A
misconfigured budget key fails with the file, the line and the expected keys.

**Both modes.** Interactive: ratatui and Ink through ConPTY. Non-interactive:
`run -p --json`, `--max-turns`, `--budget`, `agent_inspect`, and `orrery
session show <id> --agent <agent>` for a sub-agent's thread. Fixture
provider only.

---

## Parts — one agent each

### A · Tools that work on Windows

1. The broker passes a shell command to `cmd /C` unescaped (`raw_arg` on
   Windows); unix unchanged. Same for `tasks.start`.
2. The `bash` tool's description names the OS and the shell it runs
   (`cmd.exe on Windows — use PowerShell via powershell -NoProfile -Command`).
3. A timeout is its own outcome: `timed out after 30s`, with what was
   printed before it; the `timeout_ms` hint is in the message.
4. `tasks.list` shows where each task's log or thread is.
5. Tests: broker spawn test on Windows (`echo "hello"` → `"hello"`,
   `powershell -Command "$x=1; $x"` → `1`); bash timeout test; tasks.list
   test; `run -p` with a fixture calling `bash`.

### B · Budgets (0029)

1. `KernelConfig::default().budget`: no turn cap for main.
2. `[budget] maxTurns`, `maxUsd` (decimal dollars → micro-USD) in config;
   `--max-turns`, `--budget` on bare `orrery` and `run`; the cost cap is
   enforced from the priced usage (decision 0019).
3. Sub-agent cap resolution: spawn args → brief → extension config → core
   16; never above a capped parent's remaining budget. `SpawnRequest.max_turns`,
   `max_usd`; `spawn_agents` and `agents.spawn` schemas gain them.
4. The brief call may state `max_turns` / `max_usd` (a closing
   `budget:` line the brief prompt asks for; parsed, stripped from the brief).
5. Core's exit section appended to every sub-agent's system prompt.
6. Provider limits: bounded retry with back-off on 429 / quota, then a stop
   naming the provider and the wait.
7. Tests: kernel (no default cap; config and flags cap), agents
   (resolution order, narrowing, exit section present), provider retry with
   the fixture provider scripted to 429, CLI both modes.

### C · Agents always report (0030)

1. `wait_for` returns one structured outcome per child (report, failure,
   budget stop with found-so-far, cancelled, blocked); a delivered report is
   not re-delivered from the queue.
2. A budget stop, cancel or kill carries the agent's last message and a
   one-line summary of its steps.
3. `agent_inspect { id, detail? }` tool.
4. Check-in: `wait_for` wakes the producer every `checkIn` (default 300 s)
   with a digest; configurable per spawn and `[extensions.subagents]
   checkInSecs`.
5. `orrery session show <id> --agent <agent>` prints a sub-agent's thread.
6. `wait_for`'s description tells the model to inspect before re-spawning.
7. Tests: agents unit (each outcome kind; no double delivery; check-in
   fires), harness test replaying session `01a0e778`'s shape with the fixture
   provider (one spawn, budget stop, main gets found-so-far and does not
   re-spawn), CLI both modes.

### D · The indicator, the focus order, the list (0031 §1–§3)

1. Host: the indicator node by kind; focus order thread → input →
   indicator; Enter/click opens the list; the list's keys (Enter on an agent
   emits `view.switch`, D only wires the intent — E draws the view).
2. Both clients: draw the indicator, focus it, open and drive the list;
   footer key hints; 40-column form; mono.
3. Conformance fixture `ui-task-indicator.jsonl`; snapshots in both clients.
4. Tests: host publisher test, ratatui and Ink key tests (↓ from input only
   at last line + newest history), ConPTY in both.

### E · A view per agent (0031 §4–§5) — after D

1. Host: `view.switch { agent }`; send the agent's thread from its start,
   then live; the view header; the switcher node; typing in an agent's view
   → a message into its inbox; a process's view is its log, followed.
2. Main's thread keeps only the agent block; the sub-agent's tool lines move
   to its view.
3. Both clients: draw the view, the header, the switcher (←→, Enter), the
   input label.
4. Conformance fixture `ui-agent-view.jsonl`; snapshots in both clients.
5. Tests: host tests (switch, live follow, steering reaches the inbox),
   client tests, ConPTY in both (spawn, open, watch, steer, back to main).

### F · Verify

Clippy `-D warnings` on touched crates, `cargo xtask deps-check`, manual-
testing checklists (`runs-agents.md`, `clients-ratatui.md`,
`clients-ink.md`) and `LOG.md`; one run of the original prompt against
Gemini by the user.

## Order

A, B, C and D in parallel; E after D. B and C both touch `orrery-agents`:
B owns budget resolution and the spawn path, C owns waiting, reports and
inspect.

## State

### A · done (uncommitted)

| Step | Where | Tests |
| --- | --- | --- |
| A1 · a shell line reaches the shell as written | `orrery-broker` `SpawnSpec::shell` / `shell_line` (Windows: `raw_arg`, `cmd /S /C "<line>"`; unix unchanged); `orrery-ext-api` `SpawnRequest::shell` / `shell_line`; mapped in `orrery-harness/src/broker.rs`; used by `builtin.bash` and `tasks.start` (`orrery-harness/src/tasks.rs`) | `orrery-broker/tests/proc.rs` (`echo "hello"` → `"hello"`, a quoted program first, `powershell -NoProfile -Command "$x=1; $x"` → `1`); `orrery-cli/tests/shell.rs` |
| A2 · `bash` names the OS and the shell | `orrery-ext-tools-builtin/src/bash.rs` `description()`; `command` / `timeout_ms` described in the schema | `tools.rs` `bash_names_the_os_and_the_shell` |
| A3 · a timeout is its own outcome | `proc.rs` keeps the output read before the wall clock (`LimitedReader::take_into`); `SpawnOutput.timed_out`; `bash` → `Failed { code: "timed-out" }`: `timed out after Ns`, the output so far, the `timeout_ms` ceiling and `tasks.start` | `proc.rs` `a_timeout_keeps_the_output_so_far`; `tools.rs` `bash_timeout_is_its_own_outcome_with_the_output_so_far`; `shell.rs` `a_bash_timeout_says_so_with_the_output_so_far` |
| A4 · `tasks.list` says where each task is | `orrery-agents/src/tasks.rs` `listing`: `log <path>` for a process, `thread agent_inspect {"id":…}` for an agent (C's tool); the tool's description says so | `tasks.rs` `the_listing_says_where_each_task_is`; `shell.rs` `a_task_line_is_passed_as_written_and_listed_with_its_log` |

`orrery-cli/src/flows/manage.rs` still builds its own `cmd /C <line>` for a
flow's shell step; it can move to `SpawnSpec::shell` with its next change.

### B · done (uncommitted)

| Step | Where | Tests |
| --- | --- | --- |
| B1 · main has no cap by default | `orrery-kernel/src/turn.rs` `KernelConfig::default().budget = Budget::default()` | `orrery-harness/tests/budget.rs` `the_default_budget_has_no_turn_cap`; `orrery-cli/tests/budget.rs` `main_has_no_turn_cap_by_default` |
| B2 · `[budget] maxTurns` / `maxUsd`, `--max-turns` / `--budget` | `[budget]` was already read by `orrery_harness::kernel_config` (`maxUsd` dollars, `maxMicroUsd` exact); `orrery-config` validates the table (bare and under a profile; `BUDGET_KEYS` gains `maxUsd`) and an agent binding's `budget.maxUsd`; `orrery-cli/src/args.rs` global `--max-turns`, `--budget <usd>` applied in `cmd/mod.rs::setup` over the file; `run -p`'s budget stop names the limit, the flag and the key. Cost is enforced from priced usage (`TurnBudget::charge`, decision 0019) | `orrery-config` `validate::tests::the_budget_table_takes_max_usd_and_names_a_typo`; `orrery-cli/tests/budget.rs` (`max_turns_flag_caps_a_run`, `a_dollar_budget_by_flag_or_by_file_stops_a_run`, `a_bad_budget_flag_says_the_form`); help snapshots |
| B3 · sub-agent cap resolution | `orrery-agents/src/budget.rs` (`resolve`: call → brief → config → 16, per field; `narrow`: turns to a capped parent's, money to what it has left, `LimitExceeded budget.maxUsd` when nothing is); `Agents::spawn_owned`; `cap_of(agents, id)` → `Cap::describe()` (`16 turns (sub-agent default)`) for the stop. `orrery-ext-api` `SpawnRequest.max_turns`, `max_micro_usd`, `config_cap: SpawnCap`, `usd_to_micro`; `SpawnSpec.call_cap` / `config_cap`; mapped in `orrery-harness/src/build.rs`. `spawn_agents` and `agents.spawn` take `max_turns`, `max_usd`; `[extensions.subagents]` / `[extensions.agents]` `maxTurns`, `maxUsd` | `orrery-agents` `budget::tests`; `orrery-harness/tests/budgets.rs` (`a_sub_agent_stops_at_16_turns_by_default`, `the_call_then_the_brief_then_the_config`, `a_capped_parent_narrows_its_children`); `orrery-ext-subagents` `the_calls_cap_and_the_configs_reach_core`; `orrery-ext-agents` `spawn_passes_the_calls_cap_and_the_configs` |
| B4 · the brief's `budget:` line | `budget::split_brief` parses a closing `budget: max_turns=<n> max_usd=<dollars>` and strips it; core's `DEFAULT_BRIEF_PROMPT` and both extensions' `prompts/brief.md` ask for an exit condition and the line | `budget::tests::a_briefs_budget_line_is_parsed_and_stripped`; `budgets.rs` `the_call_then_the_brief_then_the_config` |
| B5 · core's exit section | `budget::EXIT_SECTION`, appended by `Agents::run_agent` to every sub-agent's system prompt (after the extension's; never persisted, so a restore does not double it) | `budgets.rs` `every_sub_agent_is_told_when_to_stop`; `budget::tests::the_exit_section_always_comes_last` |
| B6 · provider limits | `orrery-kernel/src/retry.rs` `RetryPolicy::gave_up` (`rate-limited by <provider> · retried N× · try again in 40s`) and `too_long` (a provider wait past `LONGEST_WAIT_MS` = 60 s stops at once); used in `turn.rs` `stream_pass` / the `Failed` outcome. Gemini: `RESOURCE_EXHAUSTED` is a rate limit whatever status carried it | `orrery-kernel` `retry::tests::a_rate_limit_that_ends_the_run_names_the_provider_and_the_wait`; `orrery-harness/tests/retry.rs` (`exhaustion_is_an_outcome`, `a_long_retry_after_stops_at_once_saying_when`); `orrery-ext-provider-gemini/tests/stream.rs` |
| B7 · both modes | `run -p` through the binary (above); bare `orrery --max-turns 1` driven through ConPTY (`LOG.md`) | — |

The interactive stop line (`orrery-cli/src/session.rs` `stopped_by`, part
D's file) names `budget.maxTurns` but not `--max-turns`, and not the level a
sub-agent's cap came from; C's `report.rs` can read `cap_of` for the latter.
`docs/reference/agent-tools.md` covers core's internal tools only, so it is
unchanged.

### C · done (uncommitted)

| Step | Where | Tests |
| --- | --- | --- |
| C1 · `wait_for` returns one outcome per child; a report it hands over is not delivered again | `orrery-agents/src/report.rs` (`AgentOutcome`, `OutcomeKind`: report · failed · budget-stop · cancelled · blocked · stalled · running; `WaitReport`, `Woke`); `Agents::wait_for` → `WaitReport`, `outcomes` withdraws the child's queued report from the waiter's inbox (`orrery-kernel` `Inbox::send_tracked` / `withdraw`, recorded as `inbox.claimed`); `finished` sets the status only after the report is queued, so a woken waiter always finds it; the tool answers JSON with a `next` hint | `orrery-harness/tests/reports.rs` (`a_report_reaches_the_wait_once_and_leaves_the_queue`, `a_report_during_the_wait_is_not_queued_after_it`, `a_failure_says_why_and_what_it_found`, `a_blocked_child_says_on_what`); `orrery-kernel` `run::tests::queued_input_can_be_withdrawn_once`; `agents.rs` `each_internal_tool_does_what_it_says` |
| C2 · a budget stop, cancel or kill carries the last message and a steps line | `report::Look` reads the child's own branch at the end of its run (last message with text; `16 turns · bash ×9 (3 failed) · last: …`); `report::ended` maps every `RunStop`; `Agents::report_failure` (`agent_fail`), `Agents::cancel_by(id, by)` names who stopped it. The queued `[id finished · kind]` report carries the same body | `reports.rs` `a_budget_stop_carries_what_it_found_so_far`, `a_cancel_says_who_and_what_it_found`; `report::tests` |
| C3 · `agent_inspect { id, detail? }` | `tools.rs` (offered once the run has more than one agent); `Agents::inspect` → `Inspection` (state, outcome or digest, current call, last 5 steps, turns, cost; `detail: "thread"` adds `report::thread_of`) | `reports.rs` `inspect_shows_where_an_agent_is_and_its_thread`; `agents.rs` (unknown id names the agents there are) |
| C4 · check-in | `wait_for` wakes at `check_in` (call `check_in_s` → the shortest a target was spawned with → `DEFAULT_CHECK_IN` 300 s) with `Woke::CheckIn` and a digest per working child; a timeout returns the same shape (`timed-out`), not an error. `SpawnSpec.check_in`, `SpawnRequest.check_in_secs`; `spawn_agents` `check_in_s`; `[extensions.subagents] checkInSecs` | `reports.rs` `a_check_in_wakes_the_producer_with_a_digest`; `orrery-ext-subagents` `the_check_in_is_the_calls_then_the_configs_then_cores` |
| C5 · `orrery session show <id> --agent <agent>` | `orrery-cli/src/cmd/session.rs` (branch from `agent.spawned`; header names the agent and its creator; `--json` adds `agent`; an unknown agent is a usage error listing the session's agents); tool lines show their input and outcome | `orrery-cli/tests/reports.rs` |
| C6 · `wait_for` tells the model to inspect before re-spawning | `tools.rs` description; `docs/reference/agent-tools.md` regenerated | `tools::tests::the_reference_doc_matches_the_code` |
| C7 · session `01a0e778` replayed | fixture routed by who asks (brief, child, main by tool results seen): one spawn, a budget stop at the sub-agent cap, main's wait returns `budget-stop` with the found-so-far, main answers from it, nothing re-spawned, nothing re-delivered | `orrery-harness/tests/report_replay.rs`; `orrery-cli/tests/reports.rs` (`run -p --json`); ConPTY run in `LOG.md` |

Left for E: the sub-agent's tool lines still show in main's thread
(`● agent.list_agents` under the `wait_for` line); the `wait_for` outcome is
a folded line, readable in the agent's view once E draws it.

### D · done (uncommitted)

Both clients run on the real binary with the fixture provider through
ConPTY (ratatui and Ink, 100 columns colour and 40 columns mono): `split it`
→ `1 agent`; ↑ walks history, ↓ comes back to the newest, ↓ again focuses
the indicator (inverse; `› 1a` in mono) with `enter tasks · ↑ input`; ↑ back
to the input; ↓ Enter → the list `❯ ● agent sub-1 · count the crates … ✕`
with `↑↓ move · enter view · x stop · esc close`; Enter on the row → the
list closes and the thread says `sub-1 · its own view is not built yet (plan
33 part E)`; Esc closes the list and typing reaches the input; a click on
`1 agent` opens the list. Non-interactive: `serve` + `ui.intent` over the
control wire.

| Step | Where | Tests |
| --- | --- | --- |
| D1 · the indicator by kind | `orrery-proto` `NodeKind::Footer.agents` (additive; `tasks` now counts processes); `orrery-cli` `view::FooterFacts.agents`; `Publisher::ui_tasks` counts every running agent (attached included) and every running process, each `None` at 0; `tasks_view` lists every task, an agent's row carrying `agent` (and `attached`). `cargo xtask typegen` | `session.rs` `the_indicator_counts_by_kind_and_tasks_opens_the_list` |
| D2 · `view.switch` wired | `ui.intent { node: "tasks", action: "view.switch", value: { agent?, task? } }` (one intent on the list's node; `open` from the indicator); `session::ViewTarget::of` (`{agent}` → `Agent`, `{agent:"main"}` → `Main`, `{task}` → `Task`, nothing → refused, `accepted: false`); `Publisher::view_switch` closes the list and leaves a `view-note` thread notice until E draws the view (`Main` takes it away) | `session.rs` `view_switch_reads_an_agent_a_task_or_main`, `view_switch_closes_the_list_and_says_so`; `orrery-cli/tests/serve.rs` `view_switch_is_an_intent_on_the_tasks_list` |
| D3 · cells | `orrery-cells` / `@getorrery/cells` `chrome::indicator` (`2 agents · 1 background task`, `2a · 1bg` under 64 columns, focused `inv` or `› …` in mono), `INDICATOR_MARK` / `indicator_mark` (a zero-width run so a client finds it for a click); `FooterView.agents`, `.indicator` (the client's focus) | `chrome.rs` `task_indicator`; `agent.rs` footer count; `cells-ts/test/tasks.test.ts` |
| D4 · both clients | ratatui and Ink: focus thread → input → indicator — ↓ from the input only when history is at its newest (the caret is always on the last line in both composers) and something runs; ↑/Esc back; other keys give focus back and are typed; Enter or a click opens the list (`ui.intent open`); in the list Enter → `view.switch` (`{agent, task}` or `{task}`), `x` stops, Esc closes and the input has the keys; hints `enter tasks · ↑ input`, `↑↓ move · enter view · x stop · esc close` | ratatui `fullscreen.rs` (6 new: by kind, the ↓ rule, nothing running, Enter/click opens, mono `›`, Enter on a row); Ink `design.test.tsx` "the task indicator" (6), `fullscreen.test.tsx` `reaches the indicator with ↓` |
| D5 · conformance | `ui-task-indicator.jsonl` (by-kind counts, rows with `agent`/`attached`, an agent finishing drops `agents`); `SCENARIO_COUNT` 29 in `orrery-client` and `@getorrery/client`; README row | `orrery-client` and `@getorrery/client` conformance, ratatui snapshot `conformance__ui-task-indicator`, Ink conformance (+ a fullscreen draw of the scenario in `design.test.tsx`), json round-trip |
| D6 · verify | clippy `-D warnings` on `orrery-cells`, `orrery-client-ratatui`, `orrery-proto`, `orrery-client`, `orrery-cli`; `tsc` on cells-ts, sdk-ts, Ink; checklists `clients-ratatui.md` §D3, `clients-ink.md`; `LOG.md` | — |

**Contract for E.** A client sends `ui.intent { node: "tasks", action:
"view.switch", value: { agent: "<id>", task: "<tN>" } }` (a process:
`{ task }`; main: `{ agent: "main" }`). The host parses it with
`session::ViewTarget::of` in `KernelControl::ui_intent` and calls
`Publisher::view_switch(&ViewTarget)`; E replaces that body (drop the
`view-note` notice) with the view. Left as found: ratatui's inline mode has
no indicator focus (no dock, decision 0031 open question 1); `ui-tasks.jsonl`
still sends `tasks: 2` for an agent and a process, drawn `2 background
tasks` now.

### Follow-ups, 2026-09-28

- `!command` flow steps use `SpawnSpec::shell` too (`flows/manage.rs`):
  `!echo "hi"` prints `"hi"`. `orrery-cli/tests/shell.rs`
  `a_persons_bang_line_reaches_the_shell_as_typed`.
- A sub-agent's budget stop names the level that set the cap: `16 turns
  (sub-agent default)`, `2 turns (set by the spawn call)`
  (`report::with_level`, from `Agents::finished`). `orrery-agents` report
  unit test; `orrery-harness/tests/reports.rs`.

### E · done (uncommitted)

Both clients run on the real binary with the fixture provider through
ConPTY (ratatui and Ink, 100 columns colour and 40 columns mono): a
person's `/finder …` runs an attached agent; `↓` `enter` `enter` on its row
→ its view (pinned header `finder-1 · running · 5s · 1 turn`, its brief, `●
glob *`); typing `only count src` reaches its inbox at once and its thread
shows it; the header follows it to `done · 3 turns`; `↓ ↓ ← enter` → main's
thread with only the block. Non-interactive: `serve` + `view.switch` +
`run.send` (`LOG.md`).

| Step | Where | Tests |
| --- | --- | --- |
| E1 · the view, host side | `orrery-cli/src/agent_view.rs` (props from the agent's branch rows: `brief`, `user`, `text`, `tool` with `name`/`arg`/`state` — decision 0024's main-argument rule — `sent` until the thread shows it, `note`; a process's is `log` lines from its log's tail); `Publisher::view_switch` (the `agentview` element, node `agent-view`, in the **overlay** region — it covers the thread; `main` takes it away), `draw_view` (dropped when the person moved on or nothing changed), `ui_input_prompt` per view (agent: label `to <agent>`, placeholder `Type to steer it`, hint `enter sends to <agent> · ↓ views`; process: `disabled`, label `log`); the view loop in `Session::open` (woken by a switch, a sub-agent's appended row, a typed message; 500 ms tick for the age; `Weak<Harness>`); each agent's branch remembered for after its run. `KernelControl::view_of` resolves a switch (an agent with a task, in the run, or seen; a process by task id, `{agent: "t3"}` too; else refused); `send` in an agent's view → `Agents::send("person", agent, text, Steer)` (`delivered`/`queued`; `NoRun` → a note in the view), in a log's view → a note, `rejected` | `agent_view::tests` (4); `session.rs` `view_switch_covers_the_thread_labels_the_input_and_names_the_view`; `orrery-cli/tests/serve.rs` `view_switch_is_an_intent_on_the_tasks_list`, `an_agents_view_follows_it_live_and_typing_steers_it` (switch, live frames, the steer in the agent's thread, the header to `done`, the label) |
| E1 · the switcher | `orrery-proto` `NodeKind::Footer.views` / `.view` (additive; `cargo xtask typegen`); `Publisher::ui_views` from the tasks (every agent of the session, a finished one too, and an open log), hidden at main's alone; `agentview` in `ELEMENTS` and `TIER1_ELEMENTS` | same `session.rs` test |
| E2 · main's thread keeps the block | `Narrating`: a sub-agent's `ToolUseStart` only updates its block's step; `Recording::append`: only main's tool results settle in main's thread, a sub-agent's wake the view loop | `orrery-cli/tests/agents.rs` `an_agents_tool_calls_stay_out_of_mains_thread`; the serve test (no `glob` call in main's stream) |
| E3 · cells | `orrery-cells` / `@getorrery/cells` `agent::agent_view` (element `agentview`) = `agent_view_head` (pinned by clients) + `agent_view_body`; `chrome::switcher` — a row over the footer while there are two views or more: `views main · a · b`, the one on screen `b ac` (`[name]` mono), the client's cursor `inv` (`›name` mono); under 64 columns `views ‹ name ›  2/3`. `FooterView.views`, `.view`, `.switcher` | `agent.rs` `agent_view_tests` (2), `chrome.rs` `view_switcher`; `cells-ts/test/views.test.ts` (3) |
| E3 · both clients | ratatui (`app/screen.rs`, `app/fullscreen.rs`, `app.rs`) and Ink (`screen.ts`): the view's body is the whole thread (`Thing::View`), its header pinned on the top rows, not drawn as an overlay; focus input → indicator → switcher (`↓`; straight to the switcher when nothing runs; also from a read-only log), `←→` move, `enter` → `view.switch {agent: <view>}` (scroll back to the newest), `↑` indicator/input, `esc` input; hints `enter tasks · ↓ views · ↑ input`, `←→ move · enter switch · ↑ back · esc input`; typing in an agent's view is sent at once, never queued behind the attached run | ratatui `tests/fullscreen.rs` (4 new: covers the thread, the switcher keys, a log view, typing at once); Ink `design.test.tsx` "a view per agent" (4) and "typing in an agent's view" |
| E4 · conformance | `ui-agent-view.jsonl` (switch, live redraws, `sent` → `user`, `done`, `agents` dropped); `SCENARIO_COUNT` 30; README row | `orrery-client` and `@getorrery/client` conformance, ratatui snapshot `conformance__ui-agent-view`, Ink conformance (+ a fullscreen draw in `design.test.tsx`), json round-trip |
| E5 · the interactive budget stop | `session.rs` `stopped_by`: `stopped by the turns limit … orrery --max-turns <n> … [budget] maxTurns`, the cost limit with `--budget <usd>` / `[budget] maxUsd` (part B's note) | `session.rs` `a_budget_stop_names_the_flag_and_the_key` |
| E6 · verify | clippy `-D warnings` on `orrery-cli`, `orrery-cells`, `orrery-client-ratatui`, `orrery-proto`, `orrery-client`; `tsc` on cells-ts and Ink; checklists `clients-ratatui.md` §D4, `clients-ink.md`, `runs-agents.md`; `LOG.md` | — |

Left: ratatui's inline mode has no views (decision 0031 open question 1);
the view is redrawn whole (a replace of its node, at most 400 items / 400
log lines) rather than patched per item; a sub-agent's streaming text shows
when its pass ends, not token by token; `ui-tasks.jsonl` unchanged.
