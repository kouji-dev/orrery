# Run 12: leave an agent until a command passes

Items: `Fmy4x8pnplw` (big, P2), `Fmy4y003jdx` (P3, docs), `Fmy5q2652vs` (P2).

**Look first at** `orrery run --until "cargo test" -p "fix the parser"` in a small project, then decision 0201 (proposed) and the page "One-shot runs".
**Take it out again:** revert the run's commit. Nothing is stored in a new form. The stop on repeated calls alone: `[tools] repeatLimit = 0`.

## 1. Problem

Someone gives an agent a job with a clear end ("the tests pass") and leaves, or a CI job does. Today the agent stops when it believes it is done. The
person comes back to a red suite, or CI reads exit 0 for a job that is not done. An agent that goes in circles is worse: it repeats one call until a
limit on money or steps ends it, and nobody is told why.

Limits: no paid judge, any model; the rules of the person hold; every loop ends (invariant 6); nothing is added when it is not used; stdout stays the
answer; Windows, macOS and Linux.

**Done means:** the run ends with exit 0 only once the command passed, and with 1 when it never did, after a known number of tries and within one
budget. An agent that makes the same call with the same result five times in a row is stopped, and the ending says which call and what to do.

## 2. Patterns found (2026-12-28)

1. **In Orrery:** `run -p` already starts follow-up runs when a sub-agent reports (`runs` in `cmd/run.rs`). A ledger is shared by runs that belong
   together (`Agents::begin_run`). `check_own_spawn` lets a command that is not the agent's pass the built-in "ask", while rules a person wrote decide.
2. **Exit code as judge:** Aider `--auto-test` (3 tries), Goose `retry` with checks.
3. **A model as judge:** Claude Code [`/goal`](https://code.claude.com/docs/en/goal), no default cap; Codex `/goal`. Costs a call per try, and it can be
   talked round.
4. **Identical calls:** Gemini CLI (5 repeats, one warning, then stop), OpenCode (3, asks), [OpenClaw](https://docs.openclaw.ai/tools/loop-detection.md)
   (a note at 3, waiting tools exempt).

Choice: 1 with 2; 4 with a note first. No new package.

## 3. Impact

- `orrery-cli-core`: `args.rs`, `cmd/run.rs`, `main.rs` of `orrery-cli`. `orrery-harness`: a new `until.rs`, `lib.rs`, `build.rs`, `broker.rs`, `config.rs`.
  `orrery-agents`: one ledger kept over runs. `orrery-policy`: one check. `orrery-kernel`: `turn.rs`, a new `repeat.rs`. `orrery-config`: the key's check.
- Invariants: 2 (the command goes through the rules and the audit), 6 (a cap on tries, a time limit per check). None broken.
- Decisions: 0009 (goal loops are an extension's) and 0029 (main has no cap): 0201 is proposed and amends both.
- Docs: `automate/run.md`, `reference/cli.md`, `reference/config-keys.md`. Mockup: the TUI sheet. Clip: `run-until`.

## 4. Options

| Option | Solves | Fits | Speed | Safe | Simple | Undo | Sum |
|---|---|---|---|---|---|---|---|
| A. The run's own rule in `run -p` | 5 | 5 | 5 | 5 | 4 | 5 | 29 |
| B. An extension that drives the loop | 2 | 4 | 4 | 4 | 3 | 5 | 22 |
| C. A model judges the talk | 3 | 3 | 2 | 3 | 3 | 5 | 19 |
| D. Docs recipe only | 2 | 5 | 4 | 3 | 5 | 5 | 24 |

B cannot: a driver has 5 seconds, is also asked for helpers, and sets no exit code. **A**, with D's recipe for shells and other agents.

## 5. Decision, and what we give up

A. Given up: no judging of goals a command cannot check; no `/until` in a session yet (`Fmy6kb98icm`, next part); the first try always runs, also when
the command passes already ("add a feature until the tests pass" starts green).

## 6. Design

### 6.1 `orrery run -p "…" --until "<command>" [--tries N]`

- `--tries` is how many times the command is checked: default 10, at least 1. It needs `--until`. An empty command is a usage error.
- **Order:** the prompt's run, then every sub-agent's report, then the check. Exit 0 of the command: done, exit 0. Else the next try gets the failure
  as its input, with the lead `try 2 of 10 · cargo test failed (exit 101)`. After the last failure: exit 1.
- **A run that ends any other way** (budget, a refused run, failed, left) ends everything with its own code. The command does not run then.
- **A passing command decides:** exit 0 also when the last tool call was refused.
- **What the model gets:** the command, how it ended, the last 4,000 characters of its output, and "fix the cause; do not change what the command
  checks to make it pass".
- **Rules:** the command is the person's, typed by them. A `deny` or `ask` that matches it decides; the built-in "ask about every command", the
  closed default and the agent's own scope (a read-only profile) do not apply. It is asked **before the first model pass**, so a refusal costs
  nothing: exit 4. It is asked again at each start (a permission lives 5 minutes), and every start is in the audit.
- **Where:** the working folder, the platform's shell, the same containment and hidden keys as `bash`, no stdin.
- **Time:** 30 minutes per check, or `[budget] toolTimeoutMs` when that is longer. Past it the tree is killed, and that counts as a failure.
- **Output is read as it comes** and only the end is kept, so a check that prints gigabytes costs 32 KB.
- **Money and tokens** (`--budget`, `maxUsd`, `maxTokens`) hold for all tries together, sub-agents included: `Agents` keeps one ledger and uses it
  whenever main's run begins, in a new tree too. `--max-turns` and `wallClockMs` hold per try.
- **Said on stderr**, one line per check, also with `--json`. stdout stays the last answer, or the frames.
- **Leaving** (Ctrl+C, or the client that draws it is gone) is one signal: it kills the check, no further try starts, exit 1. `--continue` carries on
  the session as an ordinary prompt; `--until` is given again.
- **Between tries** finished sub-agents are forgotten, as between any two runs. A task the agent left running (a dev server) runs during the check.

### 6.2 Identical calls

- In the kernel, per run: one hash over a **round**: every call of a pass, its tool, arguments and what the model is shown as its result, the call's
  own id left out. Every way a call can settle counts (unknown tool, broken arguments, refused). How many rounds in a row were the same.
- After the 3rd: a note to the model, added after the round's results, so nothing already sent changes: "the same call gave the same result 3 times".
  After the 5th (the limit): the run fails with `repeated-call`, naming the tool and the key. Exit 6, or the red line in a session, where the person
  just writes again. Five equal calls inside one pass are one round.
- Another call, another result, or new input starts the count again. A round with one of Orrery's own agent or task tools never counts: they wait.
- `[tools] repeatLimit`, default 5, `0` is off. A limit under 4 gives no note.
- Holds for sub-agents too: their parent is told, as with any failure.
- **Not caught:** a result that differs each time (`cargo test` prints its duration), two calls in turn (A, B, A, B), and an ACP agent's own calls,
  which Orrery does not run. **Caught wrongly:** polling something that does not change; the note says to wait longer in one command.

### 6.3 The page

`automate/run.md`: `--until` first, then a recipe for a plain shell loop (sh and PowerShell), with a cap, a budget per try and a look at changed tests.
Exit code 1 is corrected.

### Failures

| What | Then |
|---|---|
| The command does not exist | the shell says so and exits non-zero: the model is told, tries are used up, exit 1 |
| It cannot be started at all | exit 6 with the reason; no more tries |
| It leaves a server running that holds the output open | the check ends half a second after the command, and the tree is killed |
| Output that is not UTF-8 | shown with replacement characters |
| `test.cmd` in the folder on Windows | as in `bash`, the current folder is not searched: write `.\test.cmd` |
| No price known for the model | `--budget` cannot hold, as today; tries still do |

## 7. Shared patterns

New: **a command the person typed** (`PolicyEngine::check_typed`), used by `--until` and later `/until`. Added to `product/patterns.md`.

## 8. Tasks

1. Kernel: `repeat.rs`, wiring, key. 2. Agents: one ledger over runs. 3. Policy: `check_typed`. 4. Harness: `until.rs`. 5. CLI. 6. Docs, decision, mockup,
clip. 1 is independent of 2 to 5.

## 9. Targets

- Tests: pass at once, pass on the second try, never pass (1), a run that fails (its own code, command not run), denied before any pass (4), budget over
  tries (3), a hung command, huge output, `--tries` without `--until`; note at 3, stop at 5, off with 0, waiting tools exempt, another result resets.
- A run without `--until`: no extra work. Counting a call: under 1 ms for a 64 KB result, no copy of it kept.
- Security: the command line only from the person's arguments; never from config, a repo or the model. The output is data for the model, as `bash`'s is.

## 10. Way back

See the top. Session logs hold ordinary runs and results only.

## 11. What the fresh reader found

Fixed above: leaving during a check went on; the ledger was new at each try; large results never matched (they name their file); calls that settle
early were not counted; parallel calls ended the run before the note; the note could not go inside every result; a read-only profile refused the
person's own command; a server holding the output open would have held the check. Written as limits: durations in results, polling, ACP agents.

## 12. As built

- `Fmy4x8pnplw`: `orrery-harness/src/until.rs` (new), `broker.rs`, `lib.rs`, `build.rs`; `orrery-policy/src/engine.rs` (`check_typed`);
  `orrery-agents/src/lib.rs` (`share_budget`); `orrery-cli-core/src/args.rs`, `cmd/run.rs`; `orrery-cli/src/main.rs`; tests `orrery-cli/tests/until.rs`.
- `Fmy5q2652vs`: `orrery-kernel/src/repeat.rs` (new), `turn.rs`, `top.rs`; `orrery-harness/src/config.rs`; tests in `orrery-harness/tests/budget.rs`.
- `Fmy4y003jdx`: `docs-site/automate/run.md`, with `reference/cli.md` and `reference/config-keys.md`.
- All: decision 0201, `vision.md` §5, `product/patterns.md`, board "List 2 · 42", clip script `run-until` (to render: a take calls a paid model).
- After the review: a message sent during the last repeat is answered; `repeatLimit` is checked (`orrery-config/src/validate.rs`); two time-outs in a row end
  it; an `ask` refuses before anything is spent; output is marked as a program's, 4,000 characters, not 8,000; a client that closes ends the tries; the audit names the
  person; images are not copied to be counted; both recipes attach the output. Not changed: a trusted project may raise `repeatLimit`, as it may every limit.
- Not tested by a test: two time-outs in a row (each takes 30 minutes) and a client that closes between tries.
- Different from the plan: the limit of 5 is set where the configuration is read, not in the kernel's own default, so code that builds a kernel by hand
  keeps what it has. One old test that makes 20 equal calls on purpose now turns the limit off.
