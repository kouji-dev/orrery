# 32 · Tasks, briefs and resume

**Goal.** Quit while an agent works, run `orrery --continue`, and it carries
on. A sub-agent starts from a short brief its producer wrote, not from
nothing and not from the whole conversation. `/code-reviewer …` is one block
in the thread that updates in place, and Esc stops it. Sub-agents and a dev
server are background tasks behind a status-line count and `/tasks`.

**Covers.** Decisions [0025](../decisions/0025-agents-as-built-settled.md),
[0026](../decisions/0026-context-creator-brief.md),
[0027](../decisions/0027-attached-and-background-tasks.md),
[0028](../decisions/0028-quit-is-not-cancel.md). Follows plan 31.

---

## Impact check

| Touches | Holds? |
| --- | --- |
| Invariant 1 — capability rule | Holds. A brief never widens a grant; a process task goes through the broker |
| Invariant 2 — communication | Holds. `/tasks` ✕ and Esc are intents (`tasks.stop`, `turn.cancel`) |
| Invariant 6 — every loop terminates | Holds. The brief call is one bounded model call on the producer's budget; a process task is not a hold, so it never keeps a run alive |
| Invariant 9 — no backpressure | Holds. Replace-by-id is a publish like any other |
| Invariant 10 — extension API stable | Holds. `SpawnRequest` is `#[non_exhaustive]`; `brief_prompt` is additive; `with_surface` keeps its old form |
| Invariant 11 — denial is a value | Holds. `RunStop::Closed` is a value |
| Invariant 12 — chrome is the host's | Holds. The status-line count and `/tasks` are host chrome, declared once, drawn by both clients with a conformance fixture |
| Invariant 13 — lineage | Holds. The brief is recorded with `agent.spawned`; stopped children stay in the lineage |
| Decision 0003 — config is the setup | Brief prompts are extension config (`[extensions.subagents] briefPrompt`, `[extensions.agents] briefPrompt`), settable by hand |

**UX.** Quit then `--continue`: the thread shows `resumed · <n> agents
continuing` and the work goes on. Attached agent: one block, `● name · step`
while it runs, folded result when done; Esc stops it and the block says
`■ stopped`. Background: `2 tasks` in the status line (hidden at 0); `/tasks`
lists kind, label, state, age, port; ✕ or `x` stops the selected row; empty
list says `no tasks running`. At 40 columns the count stays, labels truncate.
No colour: state words, not glyphs.

**DX.** An extension passes `brief_prompt` and `SpawnContext::Summary`; an
omitted prompt uses core's default. A surface id is a string; publishing it
again replaces it. `tasks.start` / `tasks.list` / `tasks.stop` are tools, so
the model and scripts reach them like any tool.

**Both modes.** Every part is tested interactive (ratatui and Ink through
ConPTY) and non-interactive (`run -p`, `--json`, pipe), fixture provider only.

---

## Parts

### A · Resume (0028)

1. `RunStop::Closed` in `orrery-proto`; `run.stop: closed` in the log.
2. Quit paths (Ctrl+D and `/quit` in both clients, serve shutdown, SIGINT /
   console close) cancel with reason `closed`.
3. `resume::plan` treats `closed` like a missing stop.
4. The run an attached task opens goes through `run_named` (or writes the
   same entries).
5. `resume::choose(Continue)` skips sessions with no turn.
6. Tests: `orrery-harness/tests/resume.rs` (closed resumes, cancelled does
   not, attached run recorded); `orrery-cli` tests for both modes (quit
   mid-agent then `--continue`; `run -p` killed mid-run then `--continue`;
   empty session skipped).

### B · Briefs (0026)

1. `SpawnRequest.brief_prompt`; `SpawnContext::Summary` built: one model
   call on the producer's branch with the brief prompt, the answer seeds a
   fresh branch after the child's system prompt.
2. Core's default brief prompt; the call is charged to the producer.
3. `agent.spawned` records the brief; restore puts it back.
4. `orrery-ext-subagents` and `orrery-ext-agents` ship a brief prompt
   (config key `briefPrompt`), spawn `Summary` by default; an agent file's
   `context:` wins.
5. Node SDK types.
6. Tests: `orrery-harness/tests/run_agent.rs` (summary seeds the brief, uses
   the default prompt, no widening), extension unit tests, CLI pipe test
   with the fixture provider.

### C · Surface ids (0025)

1. `with_surface` takes an id (old form kept, no id); the host replaces a
   surface with the same id in place.
2. `orrery.agent-result` uses the agent's id: one block from spawn to end.
3. Both clients and `@getorrery/cells` honour replace; conformance fixture.
4. Remove the bare-command dock form (`form_fields`); a bare command missing
   required fields prints its usage.
5. Tests: surfaces unit test, conformance snapshot in both clients, flows
   test for the usage refusal.

### D · Tasks (0027) — after A and C

1. Core task registry per session (`agent` and `process`), `task.*` on the
   wire and in the log.
2. Attached task: `/<agent>` starts the task in the main thread; Esc cancels
   it; stopping the main thread marks sub-agents `stopped`.
3. Process tasks: `tasks.start` (broker-checked command, cwd, optional
   port), `tasks.list`, `tasks.stop`; survive run cancel; killed on session
   exit; `lost` on resume.
4. Clients: status-line count, `/tasks` list with ✕; the subagents panel
   (L2·14) removed; conformance fixture.
5. Tests: registry unit tests, CLI both modes, both clients' snapshots and
   ConPTY.

#### D · the host ↔ client contract (D1 host, D2 clients)

Changed only with a note here.

| What | Shape |
| --- | --- |
| Status-line count | `footer.tasks: u32?` on the `footer` node — running **background** tasks (sub-agents and processes; an attached agent is not counted). Absent at 0: hidden. Fed like `tokens` (`View::footer_with`) |
| The list | While open, dock node `tasks` = `Element { el: "tasks", props: TasksView }`. `TasksView { items: [TaskRow], cursor: usize? }`, `TaskRow { id, kind: "agent"\|"process", label, state: "running"\|"done"\|"stopped"\|"killed"\|"failed"\|"exited"\|"lost", age: "12s"\|"3m"\|"1h", port: u16? }`. Background tasks only, oldest first; finished ones stay listed. The host sends `cursor: null`: the cursor is the client's. `items: []` is the empty state (`no tasks running`). The host redraws it on every task change and each second while open (the ages) |
| Open | `command { name: "tasks" }` — typing `/tasks` |
| Stop a row (✕ / `x`) | `command { name: "tasks", args: "stop <id>" }` — the same as typing `/tasks stop <id>`: the tool `tasks.stop { id }`, called as the person. Also accepted: `ui.intent { node: "tasks", action: "stop", value: "<id>" }` |
| Close (Esc on the list) | `command { name: "tasks", args: "close" }` or `ui.intent { node: "tasks", action: "close" }`: the host takes the node away |
| No screen (a pipe) | `/tasks` and `/tasks stop <id>` run as a command's run and print the tool's text |
| Wire | `task.changed { seq, task: TaskInfo }` on every change; AG-UI `CUSTOM` named `orrery.task` |
| L2·14 | The `agents` dock node is no longer published |

### E · Verify

Clippy `-D warnings` on touched crates, `cargo xtask deps-check`, the
manual-testing checklists and `LOG.md`.

## State

### A · Resume — built 2026-09-27

Both modes run on the real binary with the fixture provider: the stdin pipe
and `run -p --json` (CLI tests), `serve` stopped by `CTRL_BREAK` mid-agent
(exits 0, `--continue run -p` carries it on), and ratatui and Ink through
ConPTY — Ctrl+D while `sub-1` works exits at once; `orrery --continue` starts
the run by itself and the thread says `[resumed] These agents were interrupted
… sub-1 (created by main)`; Esc then Ctrl+D, then `--continue`, starts
nothing.

| Step | Where | Tests |
| --- | --- | --- |
| 1 · `RunStop::Closed` | `orrery-proto` `RunStop::Closed { usage }`, `kind()` `closed`; the kernel carries the run's usage into it (`with_usage`); `orrery-cli` draws it as a cut-off turn (`CancelReason::Shutdown`), `run -p` exits `1` saying `closed before it finished` and how to carry it on | — |
| 2 · quit paths close | `Harness::close()`: `run.stop: closed` written **first** (`Recorder::close_run`), then the run stopped with `Closed` (`Agents::stop_run`). `KernelControl::close_all` + `settle(2s)` (waits for the run, then `Recorder::flush`). Called by bare `orrery` after the renderer returns (ratatui Ctrl+D / `/quit`, the json client's `/quit`) or on the terminal closing (`quit_signal`: close, shutdown, logoff, break; `SIGHUP`/`SIGTERM`); by `--ui <client>` after the client exits (Ink); by `serve` on ^C / break / close; by `run -p` on ^C. Ctrl+D no longer sends a cancel in ratatui or Ink (Ink also exits once it is done, instead of hanging on its subscription); the json client's `/quit` leaves at once (stdin EOF still waits). Esc and `turn.cancel` stay `cancelled`, and Esc on an attached task's run records it `cancelled` (`Harness::cancel_attached`) | ratatui `composer.rs`, `consent.rs`, `fullscreen.rs` `ctrl_d_quits_without_cancelling_busy_or_idle`; Ink `design.test.tsx` `ctrl+d leaves without cancelling, busy or asked` |
| 3 · `closed` is cut off | `resume::plan`: the last run is cut when it has no stop **or** its first stop is `closed`, and it is read up to that stop — what the close itself recorded (agents stopped, their reports) is not the run as it was | `orrery-harness/tests/resume.rs` `a_closed_run_is_continued_with_its_agents_as_they_were`, `a_cancelled_run_is_not_continued` |
| 4 · attached task's run recorded | `Recorder::run_start` / `run_stop` track the run in flight; `run_named` and the facade's `open_for_attached` (run id `attached-<id>`, input = the task) both go through them; the facade ends it `completed` / `failed` on join, `closed` on a quit | `an_attached_tasks_run_is_recorded_and_a_quit_continues_it`, `an_attached_task_that_finishes_ends_its_run_completed` |
| 5 · `--continue` skips empty | `resume::choose(Continue)`: newest session with `turns > 0`; `--resume <id>` unchanged | `continue_skips_an_empty_session_and_resume_still_opens_it`; `orrery-cli/tests/resume.rs` `continue_skips_an_empty_session` |
| 6 · both modes | `orrery-cli/tests/resume.rs`: `a_quit_mid_agent_is_carried_on_by_continue` (pipe: `/quit` mid-agent, bare `--continue` starts by itself, `sub-1` named), `a_run_killed_mid_agent_is_carried_on_by_continue` (`run -p` killed, `--continue run -p`), `a_cancelled_run_is_not_carried_on` (`serve` + `turn.cancel`, then `--continue` starts nothing). ConPTY and `serve` break by hand: `LOG.md` | as listed |

Left as found: no extension implements `on_resume` yet, so a continued run
restores its agents as a record and tells the main agent to delegate again
(decision 0014 §7) — the `resumed · <n> agents continuing` line waits on an
extension asking for its agents back. A continued session still does not
redraw its earlier conversation (plan 25).

### B · Briefs — built 2026-09-27

Both modes run on the real binary with the fixture provider: `run -p --json`
(CLI test) and the ratatui TUI through ConPTY (`review my code` →
`agents.spawn`: the brief pass is spent before the agent's own, the thread
shows only `▸ code-reviewer · done` and the answer, and the turn's `114 tok`
is the brief's, charged to the main agent).

| Step | Where | Tests |
| --- | --- | --- |
| 1 · `brief_prompt`, `Summary` built | `SpawnRequest.brief_prompt` (additive; `SpawnContext::built()` is true for all three); `SpawnSpec.brief_prompt`; `Kernel::write_brief(branch, prompt, task, for_agent, cancel)`: one tool-less pass over the producer's materialised branch (open tool calls dropped) with the prompt as the whole system prompt, the task as the last message; nothing written to the branch; its stream is the child's (`current_agent`), so no client narrates it. `Agents::spawn_owned` writes it after every narrowing check and before the branch exists (a failed brief spawns nothing: `SpawnError::Brief`); the child runs on `fresh_branch`, first input `<brief>\n\n## Your task\n\n<task>`. A producer with no turns yet gets no brief call (as a fork of nothing) | `orrery-harness/tests/run_agent.rs`: `a_summary_agent_starts_from_the_brief_its_creator_wrote`, `nothing_said_yet_means_no_brief_call`, `a_brief_never_widens_and_a_refused_spawn_writes_none` |
| 2 · default prompt, charged to the producer | `orrery_agents::DEFAULT_BRIEF_PROMPT`; the facade maps `Summary` + no prompt to it. `orrery_kernel::charge_call`: a task-local the kernel scopes around each tool dispatch; what a call spent on the model is charged to that turn's budget after it returns (a person's command outside a run charges nothing). Audited as a `model.request` | `a_summary_spawn_without_a_prompt_uses_cores_default`, `a_brief_is_charged_to_the_turn_that_spawned` (exactly one brief's tokens more than the same run without) |
| 3 · recorded, restored | `AgentEvent::Spawned.brief`, `agent.spawned { brief }`, `RestoredAgent.brief` → `Node.brief`; `orrery_agents::brief_of` | `orrery-session` entry round-trip; `orrery-harness/tests/resume.rs` `a_restored_agent_gets_its_brief_back` |
| 4 · the extensions | `orrery-ext-subagents`: `BRIEF_PROMPT` (`prompts/brief.md`), `[extensions.subagents] briefPrompt`, every spawn `Summary`. `orrery-ext-agents`: `BRIEF_PROMPT` (`prompts/brief.md`), `[extensions.agents] briefPrompt`; `AgentFile.context` is `Option` — the call's `context`, else the file's `context:` header, else `Summary`; the agent-creator stays `Fresh`. Both manifests document the key | unit tests `sub_agents_start_from_a_brief_with_the_shipped_or_configured_prompt`, `an_agent_starts_from_a_brief_unless_its_file_or_the_call_says`, parser test; `orrery-cli/tests/subagents.rs` `a_sub_agent_starts_from_the_brief_its_creator_wrote` (the key in `config.toml` alone; the log and the child's branch read back; the brief is not a message); `tests/agents.rs` gains the brief pass |
| 5 · Node SDK | Not built: the Node SDK has no spawn call (no `agents/*` RPC method exists), so there is no request to type. A Node extension reaches spawning only through a Rust extension's tool today | — |
| 6 · verify | clippy `-D warnings` on `orrery-kernel`, `orrery-agents`, `orrery-ext-api`, `orrery-session`, `orrery-harness`, `orrery-cli`, `orrery-ext-agents`, `orrery-ext-subagents`; `deps-check`; checklist `runs-agents.md` §B2 and `LOG.md` | — |

### C · Surface ids — built 2026-09-27

Both modes run on the real binary with the fixture provider: `run -p --json`
and the stdin pipe (CLI tests), and ratatui and Ink through ConPTY —
`/code-reviewer review the diff` draws `● code-reviewer · running` over its
step, then the same block becomes `▸ code-reviewer · done · 4s`; the model's
`agents.spawn` shows the running block beside its call, folded into the call
when it returns; `/code-reviewer` bare prints `usage: /code-reviewer <task> ·
task: What it should do`.

| Step | Where | Tests |
| --- | --- | --- |
| 1 · `with_surface` takes an id | `orrery_ext_api::offer::with_surface_id(value, id, surface)` beside the old `with_surface` (no id, drawn once); `surface_id(&str)`: the same string is always the same `SurfaceId` (a name-based uuid, version 8), so the extension and the host address one block. Replace in place: the kernel store keys an id'd surface on its id, whichever call emits it (`surfaces.rs`); both client stores (`orrery-client`, `@getorrery/client`) replace a `/surfaces/<id>` publish where the id was drawn, in any turn, and a call result carrying the id folds the live copy into the call from any turn | `offer.rs` `a_surface_id_is_stable_and_the_old_form_has_none`; `surfaces.rs` `a_surface_with_the_same_id_is_replaced_in_place` |
| 2 · the agent's block | `orrery-ext-agents` returns its result under the agent's id; the host draws the running block: `Publisher::agent_blocks` publishes `orrery.agent-result` under `surface_id(<agent id>)` for each attached agent of the main thread (`Agents::is_attached`) — `running` with its step while it works, `stopped` when cancelled — and leaves done/failed to the tool's result; an attached agent is no longer a row in the agents panel | ext-agents `spawn_runs_the_agent_through_core_attached_and_returns_its_block` (the id); `orrery-cli/tests/agents.rs` `an_attached_agent_is_one_block_from_spawn_to_end` (`run -p --json` and the pipe: one id, `running` first, `done` last) |
| 3 · both clients | `orrery-cells` / `@getorrery/cells` `agent_result`: `● name · running` over its step, `■ name · stopped · 4s`, the folded result as before; the state is always a word. Conformance `ui-agent-block.jsonl` (scenario count 29): replaced within its turn, from a later turn, and folded into the call | ratatui conformance snapshot `conformance__ui-agent-block` + `fullscreen.rs` `an_attached_agent_is_one_block_from_spawn_to_end`; Ink conformance snapshot + `design.test.tsx` `draws an attached agent as one block from spawn to end`; `@getorrery/client` conformance |
| 4 · no bare-command form | `form_fields` removed from `orrery-cli` `flows.rs`; typed text goes to the tool's text field, or pre-fills its `x-seed` fields; a command missing a `required` / `x-required` field is refused with `usage: /<command> <field> · field: <description>` (a flow error: `RUN_ERROR` down a pipe, `✗ error` in the TUI) | `flows.rs` `a_command_missing_a_required_field_prints_its_usage`; `tests/agents.rs` `a_bare_command_missing_its_task_prints_its_usage` |
| 5 · verify | clippy `-D warnings` on `orrery-ext-api`, `orrery-ext-agents`, `orrery-harness`, `orrery-agents`, `orrery-cli`, `orrery-client`, `orrery-cells`, `orrery-client-ratatui`; checklists `clients-ratatui.md`, `clients-ink.md`, `LOG.md` | — |

Left as found: ratatui's inline scrollback prints a settled turn once, so a
block replaced after its turn was flushed is not reprinted there (fullscreen
redraws it); the running block appears once the agent exists, so a `Summary`
spawn shows nothing during its brief call (fixed in D1 step 5).

### D1 · Tasks, core and host — built 2026-09-28

Both modes run on the real binary with the fixture provider: `run -p --json`
(the model's `tasks.start` → `tasks.list` → `tasks.stop`, and a process left
running killed when `run -p` exits — its log stops growing) and the stdin
pipe (`/tasks` prints `no tasks`, `/tasks stop t9` is refused naming what
there is), in `orrery-cli/tests/tasks.rs`; interactive through ConPTY with
ratatui and Ink over this host (D2's run, `LOG.md` 2026-09-28).

| Step | Where | Tests |
| --- | --- | --- |
| 1 · registry, log, wire | `orrery-proto` `TaskInfo { id, kind, label, state, started_ms, attached, agent?, port?, log?, pid?, exit? }`, `TaskKind`, `TaskState` (`running done stopped killed failed exited lost`); `Event::TaskChanged` (`task.changed`, AG-UI `CUSTOM orrery.task`); `NodeKind::Footer.tasks`. `orrery-session` `task.started` / `task.status`. `orrery_agents::Tasks`: one per session, ids `t1…` never reused, never emptied; `TaskSink` → `Recorder::task_sink`; `resume::plan` reads `ResumePlan.tasks` | `orrery-agents` `tasks::tests` (6); `orrery-session` round-trip; `orrery-proto` tag test |
| 2 · agents are tasks | `Tasks::on_agent_event` from the tree's sink: `Spawned` → a task (`attached` from `Agents::is_attached`), its status → the task's state, `RunEnded` with it working → `stopped` (kept). `Harness::cancel_attached` now also stops the attached run (`Agents::stop_run(Cancelled)`): the agent and what it started are cancelled, `stopped`, and the join ends. `/<agent> …` already started the task directly (part A) | `orrery-harness/tests/tasks.rs` `esc_on_an_attached_task_stops_it_and_what_it_started`, `stopping_the_main_thread_stops_its_sub_agents`, `stopping_the_only_sub_agent_wakes_its_producer` |
| 3 · process tasks | Tools `tasks.start {command, cwd?, port?}`, `tasks.list` (command `/tasks`), `tasks.stop {id}` (command `/tasks stop`) — core's, ext `tasks`, in front of the registry's host (`WithTaskTools`), not name-reserved. `orrery_agents::Launcher` ← `orrery_harness::tasks::PolicyLauncher`: the command to a shell as `builtin.bash` does, checked by `PolicyBroker::spawn_background` (the caller's subject and scope, `spawn(<command>)`), contained (job object / process group), no wall clock; stdout+stderr to `<state>/tasks/<session>/<id>.log` (64 MiB cap, then drained). Owned by the session: a run's cancel does not reach it, not a hold. `Harness::close` and `end_tasks` (`run -p`, `KernelControl::settle`) kill the trees, `killed`; a restored `running` process is `lost`, recorded, never restarted. `orrery-broker` `Child::take_output` / `wait_exit` | `tasks.rs` `a_process_survives_a_cancelled_run_and_dies_with_the_session`, `tasks_stop_kills_the_tree_and_keeps_the_row`, `a_process_running_at_a_crash_is_lost_on_resume` (real processes: the log stops growing once killed) |
| 4 · the host | `Publisher::ui_tasks` (footer count, list while open, ages each second, unchanged → nothing sent), `ui_tasks_open` / `ui_tasks_close`, `task_changed`. `KernelControl::command`: on a screen, `/tasks`, `/tasks close`, `/tasks stop <id>` are handled by the host at once — during a run too — and a stop calls `tasks.stop` as the person (`Caller::Person`); down a pipe they are the tools' commands. `ui.intent` on node `tasks`: `stop` (value `"<id>"` or `{id}`), `close`. The agents panel is not published; the closing note moved to the status (`closing … esc again to force`) | `session.rs` `the_status_counts_background_tasks_and_tasks_opens_the_list`, `closing_agents_are_said_in_the_status`; `control.rs` `tasks_commands_parse_every_way_a_client_sends_them`; `orrery-cli/tests/tasks.rs` (3) |
| 5 · the brief's blank | `AgentEvent::Starting { id, parent, attached }` once a spawn passed its checks, before the brief; `AgentEvent::NotStarted { id, why }` when the brief or branch fails. The host draws the attached agent's block at `Starting` (`writing its brief`), under the same surface id, and a failed start ends it `failed` with why | `session.rs` `an_attached_agents_block_is_drawn_before_its_brief`; `orrery-cli/tests/agents.rs` (13) |
| 6 · verify | clippy `-D warnings` on `orrery-proto`, `orrery-session`, `orrery-broker`, `orrery-agents`, `orrery-agui`, `orrery-harness`, `orrery-cli`; `deps-check`; `cargo xtask typegen` (`harness/protocol`); `docs/reference/agent-tools.md` (generated, gains the task tools); `runs-agents.md` §D, `LOG.md` | — |

Found on the way: `resume.rs` `an_attached_tasks_run_is_recorded_and_a_quit_continues_it`
raced (quit before the agent's first turn → no turn → `--continue` skipped
the session); the test now quits once the turn is written. Fixed for a
person too: `--continue` now picks a session whose run started even with no
turn yet (`resume::ran_in`; `resume.rs`
`continue_picks_a_session_whose_run_started_before_any_turn`). The
"producer stays `Thinking`" D2 saw is the fixture: its last stream,
`never-ends`, repeats, so the producer's next pass never ends; with a
finishing pass the producer is woken and completes
(`stopping_the_only_sub_agent_wakes_its_producer`).

### D2 · Tasks, the clients — built 2026-09-28

Both clients run on the real binary with the fixture provider through ConPTY
(ratatui and Ink, 100 and 40 columns, colour and `ORRERY_THEME=mono`):
`/tasks` idle → `Tasks 0 · no tasks running`, Esc closes; `split it` → the
footer says `1 task`; `/tasks` typed while the run works opens at once →
`❯ ● agent sub-1 · count the crates  6s ✕`; `x` (or a click on `✕`) →
`■`, the count gone; Esc closes and the run keeps working; at 40 mono
`[running] agent sub-1 · count…  8s ✕` and `1 task` kept.

| Step | Where | Tests |
| --- | --- | --- |
| 1 · cells | `orrery-cells` / `@getorrery/cells` `el::agent::tasks` (`TasksView`, `TaskRow`): state glyph (a word in mono), kind (`proc` under 64 columns), label cut with `…`, `:port`, age, `✕` on running rows only, carried by a zero-width `stop:<id>` run (`stop_mark` / `stopMark`) so a client finds it for a click; `Tasks N` head, `no tasks running` empty. Host chrome, not a design element: drawn by `render("tasks")`, not in `ELEMENTS`. `FooterView.tasks` → `2 tasks` / `1 task`, hidden at 0, leading the second row at 40 columns. `with_cursor` puts the client's cursor in as `cursor`. L2·14 removed: `AgentsView`/`agents`, its goldens (`golden/agents.json`, the `agents` screen), props and `_list2.py`/`_screens.py` entries | `agent.rs` `tasks_list` (4); `cells-ts/test/tasks.test.ts` (6); both design suites |
| 2 · clients | ratatui and Ink: the tasks node takes the keys while open (↑↓, `x` stops a running row, Esc/Enter close, other typing swallowed, ctrl chords fall through); `x` / a click on `✕` → `command tasks "stop <id>"`; Esc/Enter → `ui.intent {node, action: "close"}` (never a cancel); footer count and hints `↑↓ move · x stop · esc close`; `/tasks` typed while a run works is sent at once, not queued or echoed | ratatui `fullscreen.rs` (6 tasks tests); Ink `design.test.tsx` "the background tasks" (6), `fullscreen.test.tsx` "the tasks list" |
| 3 · conformance | `ui-tasks.jsonl` (count, list opened, a row stopped); `ui-agents` and `ui-agents-closing` removed; `SCENARIO_COUNT` 28 in `orrery-client` and `@getorrery/client`; README row | `orrery-client` and `@getorrery/client` conformance, ratatui snapshot `conformance__ui-tasks`, Ink conformance snapshot, json round-trip |
| 4 · verify | clippy `-D warnings` on `orrery-cells`, `orrery-client-ratatui`, `orrery-client`; `tsc` on cells-ts, sdk-ts, Ink; checklists `clients-ratatui.md` §D2, `clients-ink.md` §B; `LOG.md` | — |

Left as found: the design sheet (`design/harness/*.js`) still draws L2·14;
regenerating the goldens would bring `agents.json` back until the sheet
drops it. The ratatui inline (non-fullscreen) mode draws no dock, so no
list there. `runs-agents.md` §B still describes the agents panel (host
checklist).
