# 0201 · A run goes on until a command passes, and an agent in circles is stopped

**Status.** proposed · 2026-12-28
**Date.** 2026-12-28
**Amends.** [0009](0009-core-owns-the-boundary.md): goal loops are an extension's; [0029](0029-budgets-main-free-children-capped.md) §1: main has no limit
by default

## Context

A one-shot run ends when the model believes the work is done. For a script or a person who left, that belief is worth little: exit 0 says nothing
about the tests. An extension cannot close the gap. Its driver has five seconds, is asked for sub-agents too, and sets no exit code. And a model
that repeats one call with one result spends money until some other limit ends it, without a word on why.

## Decision

1. **`orrery run -p "…" --until "<command>" [--tries N]`.** After the prompt's run and every sub-agent's report, the command runs. Exit 0 ends it all
   with exit 0. A failure becomes the next run's input, with the end of its output. After `N` failures (10 unless said) the exit code is 1. A run that ends
   any other way keeps its own code, and the command does not run.
2. **The command is the person's.** It comes from their own command line only, never from config, a repository or the model. A `deny` or `ask` that
   matches it decides. The built-in "ask before a command", the closed default and the agent's scope do not: they are about what an agent wants. It is asked
   before anything is spent, and that question and every start are in the audit. It runs contained like any command, at most 30 minutes
   (`[budget] toolTimeoutMs` when that is longer).
3. **One budget.** Money and tokens count over all tries, sub-agents included. Turns and the wall clock count per try.
   A check that runs out of time twice in a row ends the run too.
4. **An agent in circles is stopped, main included.** When a round of calls gives the same results as the round before, it is counted. After three the model
   is told; after `[tools] repeatLimit` (5; `0` is off) the run fails as `repeated-call`. Orrery's own agent and task tools never count.
5. A loop with another goal, a judge or steps of its own stays an extension's.

`--until` is an argument of one run, like the prompt, so it has no key in config (decision 0003 is about setup).

## Consequences

- Invariant 6 holds: tries, time and rounds are all capped by the host.
- Exit 1 now also means "the `--until` command never passed".
- A check costs its own time at each try, and the last answer is printed also when it never passed.
- **Not caught:** results that differ each time (`cargo test` prints its duration), calls that alternate, and an ACP agent's own calls.
- **Caught wrongly:** polling something that does not change. The note tells the model to wait longer in one command; `0` turns it off.
- A model can still make the command pass by weakening what it checks. It is told not to; nothing proves it did not. Look at the changed tests.
- **The command runs what the agent wrote.** An agent that may write files but not start programs gets them started by `--until`. The person chose the
  command, so this is said in the docs and not refused. Only `spawn(…)` rules are about it; `shell = "deny"` is about the agent's shell.
- What the command printed reaches the model between two marks it cannot know, as information. The input itself is stored as the person's.
- `/until` in a session is not part of this: it needs its mockup first.
