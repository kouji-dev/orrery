# `node-plan-act-verify`

Shape the loop with `@getorrery/ext`: the default flow answers one input with one turn; this
one plans, acts step by step, then verifies, in one run.

| Phase | Seam | Does |
|---|---|---|
| plan | `contextSections` `plan-first` (`render`) | Asks the first turn for a numbered plan, at most `maxSteps` lines |
| plan | `interceptors["tool.before"]` `no-tools-while-planning` (gate, `main`) | Refuses every tool call until the plan is written, saying why |
| act | `driver.afterTask` `plan-act-verify` | After each turn, sends `Carry out step N of M: <step>` |
| verify | `driver.afterTask` | After the last step, asks the model to check its work against the plan; after that answers nothing and the run ends |

The driver's input goes to the run's inbox through core (decision 0078 §4), so the extension asks
only for `intercept`, not `run.send`.

## Install and select it

```
orrery install ./harness/extensions/examples/node-plan-act-verify
```

Installing replaces nothing; name the driver in `config.toml`:

```toml
driver = "plan-act-verify"

[extensions.plan-act-verify]
maxSteps = 6        # optional; the cap on steps carried out (default 6)
```

## Replay it with no model

`fixtures/` holds one recorded model pass per phase. `--provider fixture:` repeats, one file per
pass, in order:

```
cd harness/extensions/examples/node-plan-act-verify
orrery --provider fixture:fixtures/1-plan.jsonl --provider fixture:fixtures/2-step1.jsonl \
  --provider fixture:fixtures/3-step2.jsonl --provider fixture:fixtures/4-step3.jsonl \
  --provider fixture:fixtures/5-verify.jsonl run -p "Make the greeting say hello"
```

You see five turns: the three-line plan, `Carry out step 1 of 3` to `step 3 of 3` each with its
answer, the `Verify:` input listing the plan, the verify answer, and the run ends (exit 0). The
fixture ignores what is sent, so the answers are canned; the inputs between them are the driver's.

## Test it

```
orrery ext test harness/extensions/examples/node-plan-act-verify   # loads: driver, section, gate
pnpm --filter orrery-example-node-plan-act-verify test               # the flow, hook by hook
```

`test/plan-act-verify.test.mjs` covers: the plan phase refuses a tool call; the driver sends the
step inputs in order; it stops at the cap (default and `maxSteps`); it ends after verify.

## Limits

- **The cap.** At most `maxSteps` steps run (6 by default); a longer plan's rest is named in the
  verify input as not done. A plan with no numbered lines runs as one step, "the task as asked".
- **Cost.** One extra turn per step plus one for verify: a 3-step plan is 5 turns, each with its
  own model calls and tokens. Every one counts against the run's budget.
- **It cannot change the pass itself.** Core still runs each pass, checks policy on every call
  (an allowed step can still be denied or asked about), stops at the budget and `--max-turns`,
  and keeps the top still inside a turn (decisions 0008, 0078). Nothing returns "continue".
- **A refused call is still a denial.** Under `orrery run`, a tool call refused in the plan phase
  makes the run exit `4`, as any gate's denial does. The replay has none, so it exits `0`.
- **Steps follow `tasks`.** Input the person queues mid-run is a task too, and moves the step
  count on by one.
- **State is in memory, per session.** A run cancelled mid-flow leaves its plan behind: the next
  run's first turn is not held to planning (the driver starts over at its first answer). A
  restarted extension forgets the plan, and the driver then ends the run.
- **Sub-agents are not gated:** the gate takes `agents: ["main"]`, and the driver follows only the
  main agent's turns.
