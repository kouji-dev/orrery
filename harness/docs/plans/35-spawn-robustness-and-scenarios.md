# 35 · Spawns that never half-fail, and a test for every sub-agent case

**Goal.** "Run three sub-agents: a random colour, the time, Fibonacci in JS"
starts three agents in one call, at once; main answers immediately; a brief
that comes back empty is retried and never costs an agent; each brief is
written from main's conversation; the reports arrive on their own. Every
sub-agent use case has a test.

**Covers.** Decision [0034](../decisions/0034-briefs-never-block-a-spawn.md);
session `01a0e974` (2026-09-28). Follows plan 34.

---

## Impact check

| Touches | Holds? |
| --- | --- |
| Invariant 1 — capability rule | Holds. Checks run before `started`; the brief grants nothing |
| Invariant 6 — every loop terminates | Holds. One retry per brief; each agent keeps its cap |
| Invariant 11 — denial is a value | Holds. A refused task is an entry in an `ok` result |
| Invariant 13 — lineage | Holds. An id exists only for a started agent |
| Decision 0003 — config is the setup | No new key |

**UX.** `spawn_agents` answers in well under a second; each agent's block
and switcher entry say `writing its brief`, then `running`. A fallback shows
in the agent's report as `no brief: <why>`. **DX.** The spawn result is a
list; the scenario table tells an extension author what each case does.

**Both modes.** Interactive (ratatui and Ink via ConPTY) and `run -p --json`
/ `serve`, fixture provider only.

---

## Parts — one agent each

### A · Spawn and briefs (0034 §1–§4)

1. `spawn_agents` / `agents.spawn` (background) check and return at once, one
   entry per task; ids only for started agents.
2. Briefs written in the background, in parallel; `writing its brief` state.
3. Retry once on empty/failed; then fall back to the plain task with a
   `no brief: <why>` note.
4. Audit record for an empty/failed brief: stop reason, output and thinking
   token counts (the Gemini provider reports thinking tokens separately).
5. The brief call reads the producer's conversation: find why it did not
   (session `01a0e974`: 330–970 input tokens) and fix; test that a known
   line of the producer's conversation reaches the brief request.
6. Tests: harness (three tasks, one brief empty then ok; empty twice →
   fallback; all at once; ids), kernel (producer conversation in the brief
   request), CLI `run -p --json`.

### B · The scenario suite, harness level (0034 Consequences)

`orrery-harness/tests/sub_agent_scenarios.rs` — one test per case, fixture
provider; reuse existing tests where they already cover a case and list them
in the table:

| Group | Cases |
| --- | --- |
| Spawning | one agent; several in one call; partial refusal; limits (`max_children`, `max_concurrent` queues, `max_agents`); nested (depth) |
| Briefs | written from the conversation; empty → retry; failed twice → fallback; budget line honoured only when asked |
| Reports | producer idle → new turn; producer busy → joins; explicit `wait_for`; check-in digest; no double delivery |
| Endings | `agent_done`; `agent_fail`; budget stop with found-so-far; cancel (Esc); stop from `/tasks`; producer stopped → children stopped |
| Talking | steering an agent; `agent_inspect`; `ctx.agents()` from an extension |
| Leftovers | a process left running is reported |
| Resume | quit with agents running → `--continue` |

Also: the stronger `wait_for` / spawn descriptions (0034 §5) and
`docs/reference/sub-agent-scenarios.md` (case → test).

### C · The scenario suite, both modes of the binary

`orrery-cli/tests/sub_agent_scenarios.rs` (`run -p --json`, pipe, `serve`) for
the cases that reach the wire, and a ConPTY script in the manual-testing
skill for the interactive ones (spawn three, talk to main meanwhile, open a
view, steer, stop from `/tasks`), run once in ratatui and Ink.

### D · Verify

Clippy, deps-check, checklists, `LOG.md`; the user's Gemini run of the
three-agent prompt.

## Order

A, B, C in parallel. B and C write tests against decision 0034's behaviour;
a test that needs A fails until A lands and is re-run at the end.

## State

| Part | Step | State |
| --- | --- | --- |
| A | 1 · Return at once, one entry per task | Done. `Agents::spawn_owned` checks under the run lock (a spawn past its checks counts as `spawning` against every limit until it is in the tree, so concurrent spawns cannot overshoot), makes the branch, puts the node in the tree and returns; `Starting` then `Spawned` are recorded at once. `spawn_agents` tries every task: `N. started <id>` / `N. refused: <why>`, `ok` when one started, `failed` `none started:` when none did; an id is taken only in the lock that places the agent. `agents.spawn` (attached) returns its id at once and joins as before | `orrery-ext-subagents` `tests::each_task_is_answered_and_a_partial_spawn_is_ok`; `orrery-harness/tests/briefs.rs` `three_tasks_start_at_once_and_their_briefs_are_written_from_the_conversation` (briefs held until main reads the result: a spawn that waited would never return) |
| A | 2 · Background briefs, `writing its brief` | Done. `Agents::brief_then_start` on its own task per agent; status `Busy { task: "writing its brief" }` (`orrery_agents::BRIEFING`) until it starts; `/tasks` and the switcher label `sub-1 · writing its brief`, relabelled with the task on `AgentEvent::Briefed`. A message to an agent being briefed is held (`Watch.briefing`) and queued into its first run; `wait_for`, `agent_inspect`, cancel work on it; a stop while briefed ends it `cancelled` (the run's slot wait is `biased` to the stop). `AgentEvent::Briefed { id, task, brief, budget, note }` → session entry `agent.briefed`; resume takes the brief from it, and an agent left before its first run starts from its task | `briefs.rs` (the three first briefs meet at a barrier: sequential ones never would), `a_session_left_while_briefs_are_written_keeps_its_agents`; `orrery-session` entry round-trip |
| A | 3 · Retry once, then the plain task | Done. `BRIEF_TRIES = 2`; empty or failed twice → the agent starts `Fresh` from its task, `Watch.note = "no brief: <why>"`, said in every outcome (`AgentOutcome.note`, first line after the head). Its cost comes out of the agent's own share (`charged`): the spawning call has returned, so the brief is no longer charged to that turn (plan 32 B2 changed; 0026's "counts against the producer's share" holds, the child's share being carved from it) | `briefs.rs` `an_empty_brief_is_retried_then_the_agent_starts_from_its_task`; `run_agent.rs` `a_brief_is_charged_to_the_agents_own_share` |
| A | 4 · Audit record | Done. `AuditEvent::Brief` (`agent.brief`): `agent`, `attempt`, `result` (`empty`/`failed`), `why`, `stop`, `output_tokens`, `thinking_tokens` (output less the visible text, counted), `thinking_chars`. Gemini: `usage()` bills `thoughtsTokenCount` as output, so `thinking_tokens` is it; its mapper classifies a part as thought only on `"thought": true` — text parts are not misclassified. No provider change | `briefs.rs` (1292 output, 1292 thinking, `end-turn`, per attempt); `orrery-cli/tests/subagents.rs` `three_empty_briefs_cost_no_agent` (the file on disk) |
| A | 5 · Producer conversation | Not a bug. Session `01a0e974`'s main requests carry ~4 280 tokens of system prompt and tool schemas (its first request, `hi` alone: 4 287); the conversation itself was ~40 tokens at the first spawn and ~385 at the second. The brief calls (no tools, ~250-token brief prompt): 326 = prompt + ~40 + task; 672/678 = prompt + ~385 + task. The branch read is main's (`p.scope.branch`), in-flight turn included | `briefs.rs` (the person's line, marked, is in every brief request); `run_agent.rs` `a_summary_agent_starts_from_the_brief_its_creator_wrote`; B's `the_brief_is_written_from_the_producers_conversation` |
| A | 6 · B's gap (step B2) | Fixed. `Agents::stop_run` with main idle wakes main (`stopped_wake`): `[agents stopped · limit-exceeded] asked for 3, the limit is 2 (extensions.subagents.max_depth). Stopped with it: sub-1, sub-2.` — for a cap, a denial, a budget or a failure, never for a stop someone chose. Decision 0010 §6 unchanged: the cap still stops the tree | `sub_agent_scenarios::a_cap_that_stops_the_tree_while_main_is_idle_tells_main` (un-ignored, passes) |
| A | 7 · Headlines of reports queued for a starting run (C's find) | Fixed. A report that reached main while its woken run was still starting (`waking`) was queued into that run and recorded `Reported { woke: true }` with no waker call, so no client drew its `sub-N finished · …` (1 of 3 in `run -p --json`). Now its headline is kept (`RunState.main_heads`, pushed under the same lock that queues the report, and for a wake the host could not take) and recorded as `Reported { woke: false }` when main's run begins (`begin_run`, which takes reports and headlines together), so it is drawn inside that run like any report joining one. A first cut pushed the headline under a second lock and lost it when the run began in between | `orrery-cli/tests/sub_agent_scenarios.rs` `three_tasks_in_one_call_start_at_once_and_all_report` asserts all three headlines (file 6/6); `orrery-harness/tests/briefs.rs` asserts each queued report is told as joining |
| A | 8 · An agent's view ends before its run | Fixed at the source. `Publisher::flush_view` wakes the view loop and waits (≤ 1 s) for a round that began after it: that round redraws the switcher from the tasks as they are (`ui_tasks`) and the view's header. `Flows::run` (a person's command, e.g. `/finder`) and `Session::submit_led` await it before `turn_settled`, so `attach`, which stops at `RUN_FINISHED`, has seen the agent `done`. The host also redraws the view on every task change. The `serve` test waits for the view's last drawing to show the typed line and `done` instead of sleeping 8 s | `serve.rs` `an_agents_view_follows_it_live_and_typing_steers_it`: 10/10 (was ~3 in 8 failing) |
| A | 9 · Agents that outlive main's run are continued (was "Open") | Fixed. A quit with no run in flight but agents of the last run working (`Harness::close` → `Recorder::close_tree`, only after a run that ended `completed`: a stop someone chose took its agents) writes a second `run.stop` of that run, `closed`, detail `main was idle; its agents were working` (`resume::TREE_CLOSED`), before anything is stopped. `resume::plan` now: drops each quit's own record (from a `closed` stop to the next `session.start`) and reads the log as left; cut = main's run unstopped or `closed` (main continues, as before) **or** a later `closed` of the same run, **or** — no quit ran (a crash, `run -p` killed while it waits) — a `completed` run with agents still working at the log's end (`ResumePlan.outlived`, `interrupted = None`); agents are read from the **tree**, not the last run (from the latest `run.start` at which no agent worked), so a woken run cut off keeps agents an earlier run spawned; an inbox renumbered by a later run is read per inbox. `Harness::continue_agents(wake)` puts them back around an idle main (0011 §4 as amended by 0014 §7) — the host calls it once its waker is set (`KernelControl::build`); those asked back work on and their reports start main's next run (0032 §1); the rest are recorded `stopped · interrupted` (so a later resume does not read them as working) and main is woken at once, led by `sub-N interrupted · not restarted`. `run -p --continue` restores them in its prompt's run, as before. **Proposal (needs a decision, extends 0028 §1):** "a quit with main idle closes the tree: a second `closed` stop of main's last run; a log that ends with a `completed` run's agents working was cut off by a crash; either is continued with main idle, and main is woken with what was not restarted" | `orrery-harness/tests/resume.rs` `agents_that_outlived_mains_run_are_continued_and_report_to_main`, `agents_left_working_by_a_crash_are_continued`, `a_quit_with_nothing_working_closes_nothing`; `briefs.rs` `a_session_left_while_briefs_are_written_keeps_its_agents` un-hacked (main's run ends; `plan.outlived`); `orrery-cli/tests/resume.rs` `a_quit_while_only_agents_work_is_carried_on_by_continue` (pipe), `a_run_killed_while_its_agents_work_is_carried_on_by_continue` (`run -p --json`); ConPTY ratatui 6/6 (`LOG.md` 2026-09-30) |
| B | 1 · Scenario suite | Done: `orrery-harness/tests/sub_agent_scenarios.rs`, a model scripted by who asks (brief call · sub-agent · main), each pass optionally held at a gate. 11 cases no test covered: several in one call end to end (`writing its brief` while briefs are held, each report reaching main once), partial refusal (`tree.maxChildren`), `max_agents`, `max_concurrent` queueing, nested spawn reporting for its subtree, nesting past `max_depth`, the brief reading an earlier run of the conversation, a brief call that fails on the retry → plain task + `no brief:`, `wait_for` from the model handing each report over once, a steer reaching a working agent, a process left running in the report. Cases already covered are referenced, not repeated (A's `briefs.rs` for empty → retry and empty twice) |
| B | 2 · Known gap found | `sub_agent_scenarios::a_cap_that_stops_the_tree_while_main_is_idle_tells_main` (`#[ignore]`, fails): a sub-agent past `[extensions.subagents] max_depth` stops the tree (`Agents::stop_run`, decision 0010 §6) while main is idle — the `LimitExceeded` stop is set only on a running main's inbox, both agents end `cancelled`, and nothing wakes main (decision 0030 §1). Not fixed: `orrery-agents/src/lib.rs` is part A's file this round |
| B | 3 · Descriptions (0034 §5) | Done: core's `wait_for` ("Usually not needed. Reports reach you on their own … Do not wait to gather results for the person … Wait only when your next step needs a result"; `docs/reference/agent-tools.md`); `spawn_agents` description and `orrery_ext_subagents::REPORTS_REACH_YOU` closing every result; `agents.spawn` says it runs attached and returns the result, so use it when the next step needs it. Tests: `orrery-ext-subagents` `tests::the_spawn_returns_at_once_and_says_they_report_back`, `orrery-agents` `tools::tests::the_reference_doc_matches_the_code` |
| B | 4 · Reference | Done: [`docs/reference/sub-agent-scenarios.md`](../reference/sub-agent-scenarios.md), case → behaviour → harness test; the CLI column is part C's |
| C | 1 · CLI scenarios | Done: `orrery-cli/tests/sub_agent_scenarios.rs`, 4 tests, every pass after the spawn the same answer so no order of the fixture race matters. `run -p --json`: three tasks answered before any brief could be written (`N. started sub-N`), briefs side by side (all three done in ~2 passes, not 4), each report in main's thread once, `run -p` ends on main's last answer; a partial refusal (`[tree] maxAgents = 3`) exits 0 with `3. refused: … tree.maxAgents` and no `sub-3`. Pipe: reports reach main as runs on the same stdout; `/tasks` lists them `done`; closing stdin leaves. `serve` + json client (re-attached per run: `attach` follows one run): `hello` is a run of its own while three work; `ui.intent` `stop` on sub-3's row → main told `a stop from the task list`; `view.switch` sub-1 + `run.send` → into its inbox, in its view and thread; back to main. The empty-brief fallback is A's `subagents::three_empty_briefs_cost_no_agent`; the rest are referenced in the file's header and the reference table |
| C | 2 · ConPTY | Done: `.claude/skills/manual-testing/scripts/sub_agents.py` (pywinpty + pyte; copies the binary, fixture passes, `PASS`/`FAIL` per step, screens kept). Run once in ratatui and Ink at 100 columns: 15/15 checks each, the two identical — spawn `0.1s`, `3 agents`, `hello` a turn of its own, `↓` indicator, list, sub-1's view, steer, `↓ ↓ ← enter` main, `/tasks` `↓ ↓ x` sub-3 `■` + `sub-3 finished · cancelled`, every report. `runs-agents.md` §B6, `LOG.md`. Not run: 40 columns, mono |
| C | 3 · Reference | Done: the CLI column of `docs/reference/sub-agent-scenarios.md` and its "Through the binary" section |
| C | Found | A report that reaches main while main's woken run is still starting is queued (`route_to_main` → `ToMain::Queued`, `Reported { woke: true }`) and answered, but nothing draws `sub-N finished · …` for it: `session.rs` notes only `woke: false`, and only the waking report leads the run. Seen in `run -p --json` (one headline of three) and down a pipe. Not fixed: `orrery-agents` / `session.rs` are not part C's |
| Verify | 2026-09-30 | Every test the reference table names, per file, 3× each: harness `sub_agent_scenarios` 12, `fire_and_forget` 2, `briefs` 3, `agents` 11, `budgets` 4, `reports` 8, `report_replay` 1, `tasks` 6, `resume` 14; `orrery-ext-subagents` lib 12 + `brief_prompt` 1; `orrery-agents` `report::tests`/`tools::tests` 7 + `brief_prompt` 1; `orrery-ext-agents` lib 25 + `brief_prompt` 1; `context_api` 1; host-rpc `offers` 5; node SDK `ctx.agents` 1; CLI `sub_agent_scenarios` 4, `background` 2, `subagents` 4, `reports` 1, `serve` 12, `resume` 7 — all 3/3 but one: `serve::outlives_a_client` hung 2/2 (a test race: its first client was killed after a fixed 50 ms, before its submit landed under load, so no run began and the re-attach waited forever for `RUN_FINISHED`); now it kills that client once its `RUN_STARTED` is read, 4/4. Gaps closed: `orrery-ext-agents` `tests::the_spawn_says_it_runs_attached_and_returns_the_result` (0034 §5 for `agents.spawn`); the table's stale "known gap" rows (A6, A7 fixed them). ConPTY `sub_agents.py` extended with decision 0033 (a finished view green / a failed one red in the switcher and the header, `✓`/`✗` in mono, gone once left) and §3 (raw bytes: nothing drawn with the cursor visible, cursor only on the input box); ratatui and Ink at 100 colour, 40 colour, 40 mono: 25/25 each in colour; mono 23/23 each, and the header `✓`/`✗` check added after it passes on the screens and in an Ink mono red run. No product bug found | `orrery-cli/tests/serve.rs`; `.claude/skills/manual-testing/scripts/sub_agents.py`; `LOG.md` 2026-09-30 |
