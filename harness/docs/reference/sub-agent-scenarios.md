# Sub-agent scenarios

Every sub-agent use case, what the harness does, and the test that proves
it. Decision [0034](../decisions/0034-briefs-never-block-a-spawn.md)
(Consequences) asks for this table; plan
[35](../plans/35-spawn-robustness-and-scenarios.md) builds it.

- **Harness** tests run the harness as the binary builds it, over the
  fixture provider (no network, no key). Paths are under
  `core/crates/orrery-harness/tests/` unless a crate is named.
  `sub_agent_scenarios.rs` holds the cases no other test covered.
- **CLI** tests run the `orrery` binary: `run -p` (plain and `--json`), a
  pipe, `serve` + `attach`, and the ConPTY script in the manual-testing
  skill for what only a person at the terminal does. Filled by plan 35
  part C (`core/crates/orrery-cli/tests/sub_agent_scenarios.rs`).

`file::name` names a test function; `—` means no test yet.

## Spawning

| Case | What happens | Harness | CLI |
| --- | --- | --- | --- |
| One agent | `spawn_agents` returns at once with `started sub-1`; main's run ends while it works; its report starts main's next turn | `fire_and_forget::main_does_not_wait_and_the_report_wakes_it` | `background::run_p_stays_open_until_the_report_is_answered`; `background::serve_carries_the_report_to_main_without_a_client` |
| Several in one call | One entry per task, ids only for started agents; each is `writing its brief` until its brief is written, the briefs side by side; each runs, reports on its own, and each report reaches main once | `sub_agent_scenarios::several_tasks_in_one_call_start_at_once_and_each_reports`; `briefs::three_tasks_start_at_once_and_their_briefs_are_written_from_the_conversation` | `sub_agent_scenarios::three_tasks_in_one_call_start_at_once_and_all_report` (`run -p --json`: answered before any brief, briefs side by side); `sub_agent_scenarios::down_a_pipe_each_report_is_a_run_of_its_own`; ConPTY |
| Partial refusal | A task over a core limit is `refused: <why>` naming the key; the others start; the call is `ok`; a refused task takes no id. All refused: the call fails, `none started`, each entry listed | `sub_agent_scenarios::a_partial_refusal_is_ok_and_lists_each_task`; `orrery-ext-subagents` `tests::each_task_is_answered_and_a_partial_spawn_is_ok` | `sub_agent_scenarios::a_partial_refusal_is_a_result_listing_each_task` (exit 0, `refused: … tree.maxAgents`, no `sub-3`) |
| Limit: `max_children` | Core's `[tree] maxChildren` refuses the child past it, naming `tree.maxChildren`. `[extensions.subagents] max_children` (default 4) is a cap: a call asking for more stops the run naming `extensions.subagents.max_children` (decision 0010 §6) | `sub_agent_scenarios::a_partial_refusal_is_ok_and_lists_each_task`; `agents::a_spawn_can_only_narrow`; `orrery-ext-subagents` `tests::a_request_above_the_configured_cap_stops_the_run_naming_the_key` | `subagents::asking_for_more_than_the_cap_stops_the_run_naming_the_key` (exit 3) |
| Limit: `max_concurrent` | Agents past `[tree] maxConcurrent` wait for a slot — none refused, none runs early — and all report | `sub_agent_scenarios::max_concurrent_queues_the_rest` | — |
| Limit: `max_agents` | `[tree] maxAgents` counts the whole run, main included; past it a task is refused naming `tree.maxAgents` | `sub_agent_scenarios::max_agents_counts_the_whole_run` | `sub_agent_scenarios::a_partial_refusal_is_a_result_listing_each_task` |
| Waiting described plainly (0034 §5) | `spawn_agents` and every result say reports reach main on their own; `wait_for` says wait only when the next step needs a result; `agents.spawn` says it runs attached, returns the result, nothing to `wait_for` | `orrery-ext-subagents` `tests::the_spawn_returns_at_once_and_says_they_report_back`; `orrery-ext-agents` `tests::the_spawn_says_it_runs_attached_and_returns_the_result`; `orrery-agents` `tools::tests::the_reference_doc_matches_the_code` | — |
| Nested (depth) | A sub-agent spawns its own, one level deeper; its run stays open until its child reports, and it reports once for its subtree | `sub_agent_scenarios::a_sub_agent_spawns_its_own_and_reports_for_its_subtree` | — |
| Nested past the limit | `[extensions.subagents] max_depth` (default 2) is a cap: the spawn is refused naming the key and the tree stops; nothing past it runs | `sub_agent_scenarios::nesting_past_max_depth_is_refused_naming_the_key` | — |
| … and main is idle | The tree stops and main is woken: `[agents stopped · limit-exceeded] … (extensions.subagents.max_depth). Stopped with it: …` (plan 35 A6; never for a stop someone chose) | `sub_agent_scenarios::a_cap_that_stops_the_tree_while_main_is_idle_tells_main` | — |

## Briefs

| Case | What happens | Harness | CLI |
| --- | --- | --- | --- |
| Written from the conversation | The brief call reads the producer's branch: an earlier run's lines, main's own answers and the request that spawned all reach it; the agent starts from the brief, then `## Your task` | `sub_agent_scenarios::the_brief_is_written_from_the_producers_conversation`; `briefs::three_tasks_start_at_once_and_their_briefs_are_written_from_the_conversation` | `subagents::a_sub_agent_starts_from_the_brief_its_creator_wrote` (the brief recorded and first on its branch) |
| Empty → retry | An empty brief (only thinking, no text) is asked for once more; the agent starts from the second | `briefs::an_empty_brief_is_retried_then_the_agent_starts_from_its_task` | — (the fixture queue is raced by main and the brief; harness only) |
| Failed twice → fallback | Empty or failed twice (an empty answer, or the provider refusing the call): the agent starts from its plain task and its report says `no brief: <why>`; no id is lost; each empty or failed brief is in the audit with its stop reason and token counts | `briefs::an_empty_brief_is_retried_then_the_agent_starts_from_its_task`; `sub_agent_scenarios::a_brief_call_that_fails_on_the_retry_falls_back_to_the_plain_task` | `subagents::three_empty_briefs_cost_no_agent` (three started, two tries each, `no brief:`, the audit's `agent.brief` rows) |
| Budget line only when asked | The brief states `budget: max_turns=… max_usd=…` only when the task or the call asked for a limit; the line is a cap, stripped from what the agent reads; call → brief → config → 16 | `budgets::the_call_then_the_brief_then_the_config`; `orrery-agents/tests/brief_prompt.rs::the_core_brief_prompt_states_a_budget_only_when_asked`; `orrery-ext-subagents/tests/brief_prompt.rs::the_brief_prompt_states_a_budget_only_when_asked`; `orrery-ext-agents/tests/brief_prompt.rs::the_brief_prompt_states_a_budget_only_when_asked` | — |

## Reports

| Case | What happens | Harness | CLI |
| --- | --- | --- | --- |
| Producer idle → new turn | A finished agent's report starts main's next run (the host's waker); main answers from it | `fire_and_forget::main_does_not_wait_and_the_report_wakes_it`; `sub_agent_scenarios::several_tasks_in_one_call_start_at_once_and_each_reports` | `background::run_p_stays_open_until_the_report_is_answered`; `sub_agent_scenarios::three_tasks_in_one_call_start_at_once_and_all_report`; `sub_agent_scenarios::down_a_pipe_each_report_is_a_run_of_its_own` |
| Producer busy → joins | The report joins main's run in flight; nothing wakes main | `fire_and_forget::a_busy_main_gets_the_report_in_its_run` | `sub_agent_scenarios::serve_the_person_talks_stops_one_and_steers_another`; ConPTY |
| Explicit `wait_for` | The model waits for named agents; the wait returns one outcome per agent | `sub_agent_scenarios::wait_for_from_the_model_hands_each_report_over_once`; `reports::a_report_reaches_the_wait_once_and_leaves_the_queue`; `report_replay::session_01a0e778_one_spawn_a_budget_stop_and_main_gets_what_it_found` | `reports::a_budget_stop_reaches_main_with_what_it_found_and_its_thread_is_shown` |
| Check-in digest | A wait on a working agent wakes at the check-in (call → spawn → config → 300 s) with where each one is | `reports::a_check_in_wakes_the_producer_with_a_digest`; `orrery-ext-subagents` `tests::the_check_in_is_the_calls_then_the_configs_then_cores` | — |
| No double delivery | A report handed over by `wait_for` is withdrawn from the queue and wakes nobody; every report reaches main once | `sub_agent_scenarios::wait_for_from_the_model_hands_each_report_over_once`; `reports::a_report_during_the_wait_is_not_queued_after_it`; `fire_and_forget::main_does_not_wait_and_the_report_wakes_it` | `sub_agent_scenarios::three_tasks_in_one_call_start_at_once_and_all_report` and `sub_agent_scenarios::serve_the_person_talks_stops_one_and_steers_another` (each report once in `session show`); `background::serve_carries_the_report_to_main_without_a_client` |

## Endings

| Case | What happens | Harness | CLI |
| --- | --- | --- | --- |
| `agent_done` | Its summary is the report | `reports::a_report_reaches_the_wait_once_and_leaves_the_queue`; `sub_agent_scenarios::a_process_left_running_is_in_the_report` | — |
| `agent_fail` | Why, and what it found | `reports::a_failure_says_why_and_what_it_found` | — |
| Budget stop | Which budget and the level that set it, with its last message and a steps line as found-so-far | `reports::a_budget_stop_carries_what_it_found_so_far`; `budgets::a_sub_agent_stops_at_16_turns_by_default`; `report_replay::session_01a0e778_one_spawn_a_budget_stop_and_main_gets_what_it_found` | `reports::a_budget_stop_reaches_main_with_what_it_found_and_its_thread_is_shown` |
| Cancel (Esc) | Esc on the run that spawned them stops its sub-agents; they stay listed, `stopped`; an attached task and what it started stop together | `tasks::stopping_the_main_thread_stops_its_sub_agents`; `tasks::esc_on_an_attached_task_stops_it_and_what_it_started`; `reports::a_cancel_says_who_and_what_it_found` | `resume::a_cancelled_run_is_not_carried_on` (`turn.cancel` over `serve`) |
| Stop from `/tasks` | `tasks.stop` on an agent ends it; its producer is woken, told who stopped it | `tasks::stopping_the_only_sub_agent_wakes_its_producer` | `sub_agent_scenarios::serve_the_person_talks_stops_one_and_steers_another` (`ui.intent` `stop` on the row; main told `a stop from the task list`); ConPTY |
| Producer stopped → children stopped | Cancelling an agent cancels its subtree | `agents::cancelling_a_parent_cancels_its_children`; `tasks::stopping_the_main_thread_stops_its_sub_agents` | — |

## Talking

| Case | What happens | Harness | CLI |
| --- | --- | --- | --- |
| Steering an agent | `send_message` `steer` to a working agent lands at its next step; availability and locks decide how a message lands; typing in an agent's view steers it | `sub_agent_scenarios::a_steer_reaches_a_working_sub_agent_at_its_next_step`; `agents::availability_and_locks_decide_how_a_message_lands` | `serve::an_agents_view_follows_it_live_and_typing_steers_it`; `sub_agent_scenarios::serve_the_person_talks_stops_one_and_steers_another`; ConPTY |
| `agent_inspect` | State, current call, last steps, turns and cost; `detail: "thread"` adds its thread | `reports::inspect_shows_where_an_agent_is_and_its_thread` | — |
| `ctx.agents()` from an extension | `children`, `inspect`, `message`, `stop` — only the agents that extension spawned | `orrery-ext-api/tests/context_api.rs::the_native_binding_implements_every_extension_call`; `orrery-host-rpc/tests/offers.rs::a_node_guest_reaches_its_own_agents_only`; `extensions/node/ext-sdk/test/sdk.test.mjs` "ctx.agents lists, inspects, messages and stops" | — |

## Leftovers

| Case | What happens | Harness | CLI |
| --- | --- | --- | --- |
| A process left running | A process an agent started and left running is in its report — `still running`, its task id and log — and keeps running until stopped; the session ending kills it | `sub_agent_scenarios::a_process_left_running_is_in_the_report`; `orrery-agents` `report::tests::a_report_lists_the_processes_left_running` | — |

## Resume

| Case | What happens | Harness | CLI |
| --- | --- | --- | --- |
| Quit with agents running → `--continue` | The run closes `closed`; a continued session carries it on with its agents as they were; an extension that asks gets its agents back, cut steps closed | `resume::a_closed_run_is_continued_with_its_agents_as_they_were`; `resume::a_run_cut_off_mid_way_continues_whole_when_its_extension_asks`; `resume::a_continued_run_respawns_nothing_and_names_what_was_interrupted` | `resume::a_quit_mid_agent_is_carried_on_by_continue`; `resume::a_run_killed_mid_agent_is_carried_on_by_continue` |

## Through the binary (CLI)

CLI names are files in `core/crates/orrery-cli/tests/`; the new ones are in
`sub_agent_scenarios.rs`. Every pass after a spawn in those tests is the
same answer, so main, the briefs and the agents can race for the fixture
queue in any order. Its `serve` test watches with the json client, attached
again after each run (`attach` follows one run).

**ConPTY** is `.claude/skills/manual-testing/scripts/sub_agents.py`, run in
ratatui and Ink: three agents from one prompt (`3 agents`, `views main ·
sub-1 · sub-2 · sub-3`), `hello` to main while they work (a turn of its
own), `↓` to the indicator, `enter` for the list, `enter` for sub-1's view,
a steer typed there, `↓ ↓ ← enter` back to main, `/tasks` → `↓ ↓ x` on
sub-3 (`■`, `sub-3 finished · cancelled`), then each report in main's
thread. Then (decision 0033) finished sub-1 reopened from `/tasks` is back in
the switcher green (`sub-1 ✓` in mono), its header too, and gone once left;
a second scenario's failing agent is red (`✗`); and the raw bytes up to quit
show nothing drawn with the cursor visible and the cursor only on the input
box. Run at 100 columns colour, 40 colour and 40 `--mono`, both clients
(plan 35, Verify). What a person sees is in the manual-testing checklist
`runs-agents.md` §B6.

A report that reaches main while main's woken run is still starting (once a
known gap) is kept with its headline and drawn inside that run as joining it
(plan 35 A7); `sub_agent_scenarios::three_tasks_in_one_call_start_at_once_and_all_report`
asserts all three headlines.

## Running them

```bash
cargo test -p orrery-harness --test sub_agent_scenarios
cargo test -p orrery-cli --test sub_agent_scenarios
python .claude/skills/manual-testing/scripts/sub_agents.py                     # ConPTY, ratatui and Ink
```
