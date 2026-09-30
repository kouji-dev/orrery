# Runs, agents, resume (decisions 0008–0014)

A real model (Gemini) makes these realistic; the fixture makes them
deterministic. Do both when the change touched this area.

## A · Steer, queue, cancel

- [ ] Ask for something long (`list every file and summarise each`); while it
  works, type `only .md files` + Enter → `↳ steer: only .md files`, and the
  next step follows it.
- [ ] A queued message (steer while the agent is `focused`) shows in the dock
  until it runs.
- [ ] `esc` → stops at once; the thread says it was stopped.
- [ ] Non-interactive: `run.send` over `/control` (see `non-interactive.md` §C).

## B · Sub-agents (extension `subagents`)

- [ ] Ask: `split this into 3 sub-agents: count lines in each .rs file of
  harness/core/crates/orrery-agents/src` → the model calls `spawn_agents`;
  the footer says `3 tasks` (decision 0027: no agents panel any more). Keys
  stay with the input. `/tasks` lists them (`agent sub-1 · <task>`, state,
  age) while the run works.
- [ ] The count goes when they finish; `/tasks` still lists them, `done`.
- [ ] Each sub-agent's text does **not** leak into the main answer.
- [ ] Nor its tool calls (decision 0031 §4, plan 33 E): main's thread keeps
  only an attached agent's block; each agent's calls, text and messages are
  in its own view (`clients-ratatui.md` §D4). `run -p --json` has no
  `TOOL_CALL_START` for a sub-agent's call; `orrery session show <id>
  --agent <agent>` prints them.
- [ ] Non-interactive views: `serve`, then `ui.intent {node:"tasks",
  action:"view.switch", value:{agent:"finder-1"}}` → accepted, the
  `agentview` element in the overlay, redrawn as the agent works; `run.send`
  while it is on screen → `delivered` into the agent's inbox (its thread
  shows it); `{agent:"nope"}` or `{}` → refused; `{agent:"main"}` → the view
  goes (`orrery-cli/tests/serve.rs`).
- [ ] Cap: `[extensions.subagents] max_children = 2` then ask for 3 → the run
  stops naming `extensions.subagents.max_children` and the file; `run -p`
  exits `3`.
- [ ] `esc` during sub-agents, while main's turn runs → all of them stop
  (cascade); `/tasks` lists them `stopped`, not erased. Once main's turn has
  ended they run in the background (§B5): stop one from `/tasks`.
- [ ] [narrow] 40 columns → the count stays; `/tasks` rows truncate the label.

## B2 · Briefs (decision 0026)

A sub-agent, and an agent from an agent file, starts from a brief its
creator's model writes from the conversation — not from nothing, not from
the whole conversation.

- [ ] [both clients] With a conversation going, `review my code` (an agent
  file declared) or ask for sub-agents → one extra model call per agent
  before it starts; its text is **never** in the thread; the agent's block
  and the answer are as before. The brief's cost comes out of the agent's
  own share, not the turn that spawned it (decision 0034 §1).
- [ ] Fixture: passes `agents.spawn` call, a brief, the agent's pass, an
  answer → the agent's block shows the third pass's text (the second was
  the brief).
- [ ] `[extensions.subagents] briefPrompt = "…"` (or `[extensions.agents]`)
  → the brief is written with that prompt; unset → the shipped
  `prompts/brief.md`. `briefprompt` / `brief_prompt` → start fails naming
  the key.
- [ ] An agent file with `context: fresh` → no brief call; `context: fork` →
  it sees the conversation.
- [ ] `/code-reviewer …` as the first thing in a new session → no brief call
  (nothing said yet); the agent starts with its task alone.
- [ ] Quit while a briefed agent works, `--continue` → it carries on; the
  `agent.briefed` entry keeps its `brief` (`agent.spawned` is written
  before the brief, with none).

## B6 · Spawns that never half-fail (decision 0034, plan 35 A)

Fixture passes: main's `spawn_agents {tasks:[a random colour, the time,
Fibonacci in JS]}`, then passes that take ~3 s (`"delay_ms":3000`) so the
briefs are visible; for the fallback, a thinking-only pass (a
`thinking-delta`, `usage` with `output_tokens: 1292`, no text).

- [ ] [both clients] Ask for three sub-agents → the `spawn_agents` result
  comes back at once (well under a second), one line per task: `1. started
  sub-1` … `3. started sub-3`. Main answers while the briefs are written.
- [ ] While they are written: each agent's block (attached) and its
  switcher / `/tasks` entry say `writing its brief`; then its task, then
  `running`. The three briefs are asked for at the same time, not one after
  another.
- [ ] Type into an agent's view while it is `writing its brief` → queued; it
  reads the message after its brief and task, in its first run.
- [ ] A task over a limit (`[tree] maxChildren = 2`, three tasks) → `1.
  started sub-1`, `2. started sub-2`, `3. refused: asked for 3, the limit is
  2 (set by tree.maxChildren)`; the call is not a failure; no `sub-3`
  anywhere. All refused → the call fails `none started:` with each line.
- [ ] Every pass after the spawn thinking-only → each brief asked for twice,
  never more; every agent still starts, from its plain task; its report to
  main says `no brief: the model wrote an empty brief (stop: end-turn)`.
- [ ] `~/.orrery/audit/<session>.jsonl` → one `agent.brief` line per empty or
  failed brief: `agent`, `attempt` (1, 2), `result` (`empty` / `failed`),
  `stop`, `output_tokens`, `thinking_tokens` (output that was not visible
  text), `thinking_chars`. With Gemini, read these for the cause (0034 open
  question 1).
- [ ] Quit (`/quit`, Ctrl+D) while briefs are still written, `--continue` →
  the agents are there, each starting from its task.
- [ ] A sub-agent nesting past `[extensions.subagents] max_depth` while main
  is idle → the tree stops and main is woken: `agents stopped ·
  limit-exceeded`, naming the key.

## B3 · Agents always report (decision 0030, plan 33 C)

The fixture from `orrery-cli/tests/reports.rs`: main's pass calls
`spawn_agents {name: dir-finder, tasks: [...], max_turns: 2}` and
`wait_for {agents: [dir-finder-1]}` in one message; then a brief, the
child's pass twice (text + `list_agents`), main's answer.

- [ ] [both clients] Ask → one `spawn_agents` line, one `wait_for` line, one
  answer, `✓ done`. Main does **not** speak a second time: the report is not
  re-delivered as a queued task.
- [ ] `run -p … --json` → the `wait_for` result is JSON: `"woke":"done"`,
  `"outcome":"budget-stop"`, `"why":"2 turns"`, `"found_so_far"` = the
  child's last message, `"steps":"2 turns · list_agents ×2 · last:
  list_agents → cancelled"` (the call the budget cut off),
  and a `next` line telling the model not to spawn it again. Never
  `dir-finder-1 idle`.
- [ ] `agent_done` → `"outcome":"report"` with the summary; `agent_fail` →
  `"failed"` with `why` and the found-so-far; `tasks.stop` on it →
  `"cancelled"`.
- [ ] Check-in: `spawn_agents … check_in_s: 5` (or `[extensions.subagents]
  checkInSecs = 5`) with a child that keeps working (`never-ends`) →
  `wait_for` returns after ~5 s with `"woke":"check-in"`, the child
  `"running"` (or `"blocked"`, `waiting on …`), its steps so far.
- [ ] A child that wrote no text but whose tools answered (decision 0032
  §5) → `"found_so_far"` starts `it wrote no message; its last tool
  output:` with its last few outputs (head … tail, trimmed), never `nothing
  yet`. A child that ran `tasks.start` and ended with it running → its
  outcome has `"processes":[{"id":"t3","command":…,"log":…}]` and the
  report line `still running (read the log with builtin.read, stop it with
  tasks.stop): t3 `…` · log …`; the process keeps running.
- [ ] `agent_inspect {"id":"dir-finder-1"}` → state, current call, last
  steps, turns, cost; `"detail":"thread"` adds its thread.
- [ ] `& $orrery session show <id> --agent dir-finder-1` → header `agent
  dir-finder-1 (spawned by main)`, its task, then its own thread (tool lines
  with their input and outcome); `--json` has `agent.id`; `--agent nope` →
  exit 2 naming the session's agents.
- [ ] Gemini, the original prompt (`run a sub agent that finds the top 3 dirs
  in the current`) → one spawn; main answers from what it found, even when
  it stopped on its budget.

## B5 · Sub-agents in the background (decision 0032 §1–§2, plan 34 B)

Fixture passes (the driver in `LOG.md`, 2026-09-28): main's `spawn_agents
{tasks:[…]}`, the brief (`text-turn`), main's `Started sub-1 …`, the
child's answer with `"delay_ms":9000`, then main's replies. Which of main's
pass and the child's first pass comes first is a race; rerun until main's
comes first to see the woken path.

- [ ] [both clients] Ask for a sub-agent → one `spawn_agents` line, main's
  answer, `✓ done`; the input is free (`Ask anything`), the footer says `1
  agent`, the switcher `views main · sub-1`. Main never calls `wait_for`.
- [ ] Type `hello` while it works → a turn of its own (`> hello`, main's
  answer, `✓ done`), not a steer into a held run.
- [ ] It finishes → a new main turn appears: `sub-1 finished · completed`
  (muted), then main's answer from the report. No typed line above it.
  ⚠ known (2026-09-28): that turn has no `✓ done` line — the clients draw
  the outcome only under a typed echo (`screen.rs` `outcome:`).
- [ ] Main busy when it finishes (the race's other order, or a long answer)
  → `sub-1 finished · completed` inside main's running turn, and main reads
  the report in that turn: nothing opens a second turn.
- [ ] `/tasks` → `stop` on a working sub-agent → main wakes with `sub-1
  finished · cancelled`, why `a stop from the task list`. Esc on main's
  running turn closes working agents as before (§B) and does **not** wake
  main.
- [ ] `run -p … --json` → `RUN_STARTED`/`RUN_FINISHED` once per main run (the
  prompt's, then one per report that found main idle); the process exits
  after main answered the last report; stdout's last frame is
  `RUN_FINISHED`. Without `--json`, stdout is main's last answer
  (`orrery-cli/tests/background.rs`).
- [ ] `serve` + `attach <pipe> --ui json -p …` → the client's run ends
  without waiting; with nobody attached, `session show <id>` gets
  `[sub-1 finished · completed]` and main's answer once.
- [ ] Extension context (decision 0032 §2): a Node tool calling
  `ctx.agents.children()` → only its own agents; `inspect(id)`,
  `message(id, text)`, `stop(id)` work on those; another extension's agent
  → refused, naming its own (`orrery-host-rpc/tests/offers.rs`).

## B6 · Sub-agent scenarios (decision 0034, plan 35 C)

Driven by `scripts/sub_agents.py` (ConPTY, fixture: `spawn_agents` with three
tasks, then one answer after 15 s for every pass; a second run spawns one
agent whose pass fails). `python
.claude/skills/manual-testing/scripts/sub_agents.py [--ui rat|ink|both]
[--cols 40] [--mono] [--red-only]` prints `PASS`/`FAIL` per step and keeps
each screen and the raw bytes.
The CLI half is `orrery-cli/tests/sub_agent_scenarios.rs`; the case → test
table is `harness/docs/reference/sub-agent-scenarios.md`.

- [ ] [both] `Run three sub-agents: a random colour, the time, Fibonacci in
  JS` → one `spawn_agents` line that settles in well under a second
  (`0.1s`), `3 agents`, `views main · sub-1 · sub-2 · sub-3`; each task's
  label is `sub-1 · writing its brief` until its brief is written (`/tasks`
  opened at once; `orrery.task` in `--json`).
- [ ] [both] Main answers while the three work; `hello` → `> hello` and a
  turn of main's own, the footer still `3 agents`.
- [ ] [both] `↓` → the indicator (`enter tasks`); `enter` → the list, `❯`
  on sub-1; `enter` → sub-1's view (`to sub-1 › Type to steer it`); type a
  line → `↳ steer pending: …`, then `> …` in its thread and one more turn.
- [ ] [both] `↓ ↓` → the switcher (`←→ move · enter switch`); `← enter` →
  main's thread as it was.
- [ ] [both] `/tasks`, `↓ ↓` → `❯` on sub-3, `x` → `■`, no `✕`; `2 agents`,
  sub-3 gone from the switcher; main's thread `sub-3 finished · cancelled`.
- [ ] [both] Each report reaches main once: `sub-2 finished · completed`,
  `sub-1 finished · completed` (after its steer), main's answers, `✓ done`,
  no indicator left.
- [ ] `run -p … --json` with a brief that comes back empty twice (a
  thinking-only pass) → `started sub-1`, exit 0; `session show` has `no
  brief: the model wrote an empty brief`; the audit has the empty answer's
  tokens. `[tree] maxAgents = 3` and three tasks → `1. started sub-1 · 2.
  started sub-2 · 3. refused: … (set by tree.maxAgents)`, exit 0.
- [ ] [both] Each of the three headlines is drawn, also when reports reach
  main while its woken run is starting (fixed, plan 35 A7).
- [ ] [both] Decision 0033: `/tasks` → `enter` on finished sub-1 → its view;
  the switcher is `main · sub-1` with sub-1 selected and green (`›sub-1 ✓`
  in mono), the header `sub-1 · done` green (`done ✓`); `↓ ↓ ← enter` →
  main, sub-1 gone from the switcher.
- [ ] [both] One agent whose pass fails (the script's second scenario) →
  `sub-1 finished · failed`; its view from `/tasks`: red in the switcher and
  the header (`✗` in mono); leave → gone.
- [ ] [both] No flashing cursor (the script reads the raw bytes up to quit):
  nothing written while the terminal cursor is visible; ratatui shows it
  only on the input box row (`│`, `┃` in mono), after each synchronized
  frame; Ink never shows it (it draws its own caret).
- [ ] Every check above at 100 columns colour, 40 columns colour, 40 columns
  `--mono`.

## B4 · Budgets (decision 0029, plan 33 B)

Main is free by default; a sub-agent is always capped.

- [ ] [both clients] A long task with no `[budget]` and no flag → main goes
  past 16 passes; nothing stops it but Esc, the provider or the answer.
- [ ] `orrery --max-turns 1` (fixture: `tool-call`, `text-turn`), ask
  anything → `✗ … stopped by the turns limit. Ask again to carry on; raise
  it for a session with orrery --max-turns <n>, or once with [budget]
  maxTurns …` after one pass; the next prompt runs normally.
- [ ] `run -p … --max-turns 1` → exit 3, stderr `stopped by the turns limit`
  with `orrery --max-turns <n> run -p …` and `[budget] maxTurns`.
- [ ] `[prices.fixture]` set, `--budget 0.0001` (or `[budget] maxUsd =
  0.0001`) → exit 3, `stopped by the cost limit`. Without a price → inert,
  exit 0. `--budget lots` → exit 2 naming the form (`--budget 3.5`).
- [ ] `[budget] maxUSD = 1` → start fails with the file, the line and the
  keys there are (`maxTurns, maxTokens, wallClockMs, maxUsd, maxMicroUsd,
  toolTimeoutMs`).
- [ ] [both clients] A tool call runs up to 5 minutes by default (decision
  0032 §3): `bash` on something that takes ~40 s (`ping -n 40 127.0.0.1`)
  finishes, no `timed out after 30s`. `[budget] toolTimeoutMs = 1500` → the
  same call `timed out after 1.5s`; `timeout_ms: 30000` on a 3 s command
  under that key → it runs to the end (lengthening is allowed). Esc stops a
  call at once. `toolTimeoutMS = 1` → start fails naming `toolTimeoutMs`.
- [ ] The brief states no budget line unless the task or the spawn call
  asked for a limit (decision 0032 §4): "in a sub-agent, get the top 3 dirs"
  → the child's cap is `16 turns (sub-agent default)`, never a limit the
  brief writer picked. The three brief prompts (core, `subagents`, `agents`)
  say "never pick a limit".
- [ ] A sub-agent with no level set stops at 16 turns (`16 turns (sub-agent
  default)`); `spawn_agents … "max_turns": 2` → 2; a brief ending `budget:
  max_turns=5` → 5 and the line is not in the brief it reads;
  `[extensions.subagents] maxTurns = 9` → 9 when neither says. Same for
  `agents.spawn` and `[extensions.agents]`.
- [ ] Main under `--max-turns 4` → a child asking 10 gets 4; main under
  `--budget 1` → children share the dollar, a spawn with nothing left is
  refused `budget.maxUsd`.
- [ ] A sub-agent's system prompt ends with `## When to stop` (finish when
  done or impossible, `agent_done` / `agent_fail`, say what was found).
- [ ] Fixture error line `{"error":{"code":"rate_limited","retry_after_ms":
  3600000}}` → one attempt, then `rate-limited by fixture · retried 0× · try
  again in 60m`; with `retry_after_ms: 10` → 3 attempts, then `retried 2×`.
  Gemini: `RESOURCE_EXHAUSTED` is the same rate limit.

## C · Resume

- [ ] During a long run, close the terminal window (not a kill by name) →
  `& $orrery --continue` → the run carries on; a tool call cut off is shown
  answered `interrupted`, not re-run.
- [ ] `& $orrery --resume <id-prefix>` → that session.
- [ ] Two `orrery --continue` at once → the second is refused naming the
  first's pid.
- [ ] `run -p "…" --continue` → continues with the new prompt.
- [ ] [both clients] Kill a run while sub-agents work, then `--continue` →
  the thread says `[resumed] These agents were interrupted … sub-1 (created
  by main) …`; they are **not** re-run (decision 0014 §7).
- [ ] [both clients] Quit is not cancel (decision 0028): `ctrl+d` (and
  `/quit`) while a sub-agent works → exits at once, no `interrupted` wait;
  `& $orrery --continue` → the run starts by itself (`Continue where you
  left off.`) and the thread says `[resumed] … sub-1 (created by main)`.
- [ ] [both clients] Main answered, a sub-agent still works (decision 0032)
  → `ctrl+d` → `& $orrery --continue` → main is **not** re-run (no
  `Continue where you left off.`); it is woken at once, led by `sub-1
  interrupted · not restarted`, and answers. An extension that asks its
  agent back (0014 §7) gets it working again; its report then starts main's
  next turn. `run -p` killed while it waits for its agents, then
  `--continue run -p "go on"` → the thread names `sub-1 (created by main)`.
- [ ] [both clients] Esc, then `ctrl+d`, then `--continue` → nothing starts:
  a cancel stays stopped.
- [ ] [both clients] `/code-reviewer …` working → `ctrl+d` → `--continue` →
  the run starts; the main agent is told `code-reviewer-1` was interrupted.
- [ ] `& $orrery` then quit at once, then `--continue` → lands on the last
  session **with turns**, not the empty one; `--resume <empty-id>` still
  opens the empty one.
- [ ] `serve` with a run going → `^C` → exits `0`; `--continue run -p "go
  on"` carries the run on. `run -p` → `^C` mid-run → `closed before it
  finished`, exit `1`; `--continue run -p "go on"` carries it on.
- [ ] Pipe: `/quit` with a run going → leaves at once (closing stdin still
  waits for the run); `--continue` carries it on.
- ⚠ known 2026-09-26: a continued session does not redraw its earlier
  conversation (plan 25 not finished).

## C2 · Closing, the watchdog, lineage (decision 0014)

- [ ] [both clients] Sub-agents working → Esc → they stop and the run stops;
  the tasks count goes; nothing hangs.
- [ ] An extension that asks to wind down (`Close::Wait`, none built in yet)
  → the status says `closing N agents… esc again to force`; a second Esc
  forces at once; otherwise it is forced after `[agents] closeGrace`.
- [ ] A run where every agent waits with nothing to wake them stops with
  `nothing in the run can make progress: … waits on …`.

## C3 · Tasks (decision 0027)

- [ ] Ask the model to start a dev server (`tasks.start`, e.g. `pnpm dev`
  with `port`) → the footer says `1 task`; `/tasks` → `process pnpm dev
  :5173 · running · 3s ✕`; the log is `<state>/tasks/<session>/t1.log`.
- [ ] Esc on the run → the run stops, the process keeps running (not a hold).
- [ ] `x` on its row (or `/tasks stop t1`) → `stopped`, the count goes, the
  server is gone (its port is free), the row stays.
- [ ] Leave one running and quit (`ctrl+d`) → the process tree is gone;
  `orrery --resume <id>` → `/tasks` lists it `killed`. After a crash (kill
  the orrery process) → `lost`, never restarted.
- [ ] `/code-reviewer …` → one block, `writing its brief` first; Esc →
  `■ stopped`; `/tasks` does not list it (attached), its sub-agents are.
- [ ] A spawn refused by the rules (`deny = ["spawn(pnpm *)"]`) → the tool
  says so; no task.
- [ ] Non-interactive: `run -p --json` with the model calling `tasks.start`,
  `tasks.list`, `tasks.stop` → `CUSTOM orrery.task` events `running`, then
  `stopped`; a process left running dies when `run -p` exits. Pipe: `/tasks`
  prints the list (`no tasks`). (`orrery-cli/tests/tasks.rs`)
- [ ] `/tasks` (or the model's `tasks.list`) with a process and an agent →
  the process row ends `log <path>`, the agent row `thread agent_inspect
  {"id":"<agent>"}`: every row says where to look.

## C4 · Shell tools on Windows (plan 33 A)

- [ ] Ask the model to run `echo "hello"` with `bash` → the tool line shows
  `"hello"`, not `\"hello\"`. `powershell -NoProfile -Command "$x=1; $x"` →
  `1`. A line starting with a quoted path (`"C:\Program Files\…\x.exe" …`)
  runs.
- [ ] Ask what shell `bash` uses → the model says cmd.exe on Windows (the
  tool's description names the OS, the shell and how to call PowerShell);
  it does not try `du` / `ls` first.
- [ ] `bash` with `timeout_ms` 2000 on something slow (`ping -n 30
  127.0.0.1`) → `timed out after 2s … a larger timeout_ms (… e.g. 4000 …) …
  tasks.start`,
  with what it printed so far — never `truncated, 0 bytes`.
- [ ] `tasks.start` with a quoted line (`echo "x"`) → its log holds `"x"`.
- [ ] Non-interactive: the same four through `run -p --json`
  (`orrery-cli/tests/shell.rs`).

## D · Loop driver / router

- [ ] `router = "nope"` in config → start fails listing the routers that exist.
- [ ] `driver = "nope"` → same, for drivers.
