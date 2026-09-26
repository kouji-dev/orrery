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
  the agents panel appears in the dock: one line per agent (name, status,
  waiting on). Keys stay with the input.
- [ ] Panel disappears when the run ends.
- [ ] Each sub-agent's text does **not** leak into the main answer.
- [ ] Cap: `[extensions.subagents] max_children = 2` then ask for 3 → the run
  stops naming `extensions.subagents.max_children` and the file; `run -p`
  exits `3`.
- [ ] `esc` during sub-agents → all of them stop (cascade).
- [ ] [narrow] 40 columns → panel lines truncate the task first.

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
- ⚠ known 2026-09-26: a continued session does not redraw its earlier
  conversation (plan 25 not finished).

## C2 · Closing, the watchdog, lineage (decision 0014)

- [ ] [both clients] Sub-agents working → Esc → they stop and the run stops;
  the panel goes; nothing hangs.
- [ ] An extension that asks to wind down (`Close::Wait`, none built in yet)
  → the panel says `closing N agents… esc again to force`; a second Esc
  forces at once; otherwise it is forced after `[agents] closeGrace`.
- [ ] An agent created by a sub-agent shows `by sub-1 · …` in the panel.
- [ ] A run where every agent waits with nothing to wake them stops with
  `nothing in the run can make progress: … waits on …`.

## C3 · A flat pool (decision 0014, `[extensions.pool]`)

- [ ] Undeclared → the model has no `pool.map`.
- [ ] `[extensions.pool] max_parallel = 2`, ask to map four tasks → four
  agents `pool-1`…`pool-4`, never more than two busy in the panel; the tool
  result lists every report in order.
- [ ] Ask for 3 at once with the cap at 2 → the run stops naming
  `extensions.pool.max_parallel`; `run -p` exits 3.

## D · Loop driver / router

- [ ] `router = "nope"` in config → start fails listing the routers that exist.
- [ ] `driver = "nope"` → same, for drivers.
