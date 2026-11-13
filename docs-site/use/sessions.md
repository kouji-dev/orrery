---
title: Sessions and resume
section: Use
order: 1
---

# Sessions and resume

Every conversation is a **session**: an append-only record of each prompt, each model reply and each tool call. Sessions are stored in the workspace's state directory, `<workspace>/.orrery` by default (`--state-dir <path>` moves it).

## Come back to one

| Command | Opens |
|---|---|
| `orrery --continue` | The latest session in this workspace. Empty sessions are skipped. |
| `orrery --resume <id>` | That session. An unambiguous prefix of the id is enough. |

Both work with `run -p` too, so a script can add a turn to an existing session:

```bash
orrery --resume 01a0df68 run -p "Now write the tests"
```

A run that the last process was cut off in carries on at once. A tool call that was mid-flight is answered `interrupted`; it is never run twice. Sub-agents are not restarted: the thread says which were interrupted, and the model asks again for what it still needs.

A session already open in another live `orrery` is refused, naming that process.

## From inside a session: `/resume`

`/resume` lists this workspace's other sessions, newest first: each one's first prompt, how long ago it was last used and its turns. `↑↓` move, Enter switches to it, Esc closes and nothing changes. `/resume <id>` switches at once; a prefix of the id is enough, as with `--resume`.

The switch happens in place: this session is kept and released, the chosen one is claimed, and your next message goes to it with its whole history. The thread says `── resumed · <first prompt> · <age> ──`.

It works the same under `orrery serve` + `attach`. Down a pipe with `orrery run -p "/resume"` it is refused: use `orrery --resume <id> run -p "..."`.

**Limits**
- **The earlier turns are not drawn again** on screen: the model has them, the thread does not. `orrery session show <id>` prints them.
- **Not a full `--resume`:** a run the last process was cut off in is not carried on, sub-agents are not restored, and extension state is not reloaded. Quit and use `orrery --resume <id>` for that.
- **Refused during a turn**, or while sub-agents still work: finish or stop it with Esc first.
- **This workspace only, the newest 30.** Sessions where nothing ran are left out; `orrery session list` shows every one. No type-to-filter yet.
- **No cost column:** each row shows `$ —`.
- **A session open in another live `orrery`** is refused when you pick it, naming that process.

## List and inspect

![List sessions and inspect one](../media/session-inspect.mp4)

```bash
orrery session list              # id, turns, profile, workspace
orrery session show <id>         # one session's thread, and each top it was sent
orrery session show <id> --agent dir-finder-1   # a sub-agent's own thread
orrery session compact <id> --keep 2 --prompt "keep the retry"   # summarise it now
orrery context <id>              # what fills its window
orrery session rm <id> --yes     # delete one; --yes is always required
```

Deleting cannot be undone, so `session rm` refuses without `--yes`, even at a terminal, and prints the command to confirm it. It takes the tool output kept with the session too. Sessions live in the [project root](instructions.md#the-project-root)'s `.orrery`, wherever you start from.

![Delete a session you no longer need](../media/session-rm.mp4)

A compaction replaces the history in what the model is sent, not in the store. `session show` starts from the summary, and the original turns stay in the session.

## Replay

`replay` re-emits a stored session as events, so any client can draw any past session:

```bash
orrery replay <id> --json
```

## What it cost

Each provider declares what its models cost. The footer, each turn's last line, `/cost` in the TUI, `orrery telemetry` and `--json`'s `RUN_FINISHED.result.micro_usd` all show it. A model nothing prices shows `$ —`, never a guess. See [`[prices]`](../reference/config-keys.md#prices) to set a price yourself.

## Budgets

![Stop a run at its turn budget](../media/budget-stop.mp4)

The main agent has no limit unless you set one. Stop it with Esc, or set a budget per run.

Esc stops the main agent and every sub-agent still working, including ones an earlier run started; their extensions get `agents.closeGrace` to wind down, and a second Esc forces it. Background processes (a dev server, a watcher) keep running: `/tasks` lists them and stops each one.

Per run:

```bash
orrery --max-turns 40 run -p "..."   # model passes per run
orrery --budget 3.5                  # $3.50 per run, priced from real usage
```

or once in `config.toml` (the flag wins):

```toml
[budget]
maxTurns = 40
maxUsd = 3.5
toolTimeoutMs = 600000   # one tool call's wall clock; 5 minutes by default
```

A budget stop exits with code 3 and says which limit was reached. A cost cap does nothing on a model with no price. A sub-agent is always capped: 16 turns by default.

The wall clock and the money and token caps also stop a model pass that is still streaming, not only the next one: a pass can be a whole turn (an [ACP agent](other-agents.md)). What it said first is kept. A cost reported over the cap stops the pass at the next thing it streams, or 2 seconds later; a model whose last report crosses the cap still finishes its answer.

A sub-agent's token and money caps last its whole life: each run it makes spends from what is left, and one stopped on that cap is not woken again (a message to it is refused; start a new agent instead). Its turns are counted per run.

A capped agent and everything under it share one budget: what a sub-agent spends, its brief included, comes off its parent's and every capped agent's above it, and a child is never given more than they have left. Under a main agent with no budget, each sub-agent with a token or money cap starts a tree of its own. Main's budget is per run: a message you send starts it again, while a run a sub-agent's report woke goes on spending the same one, so `run -p --budget 1` spends at most $1 in all.

## The node keeps sessions running

`orrery node up` starts one long-running process per machine that holds many sessions. Sessions survive `node down`, an upgrade or a crash: the next `node up` lists them as `hibernated`, and the first attach or message resumes them. See [`serve` and `attach`](../automate/serve-attach.md).

## Limits

- **A shared budget can overshoot by the passes in flight.** A pass is charged to the shared budget when it ends. An agent stops its own streaming pass once that pass would spend what is left, but it does not count what other agents' unfinished passes are spending, so agents streaming at the same time can together go over by those passes.
- **Unpriced passes cost nothing to a money cap.** A model with no price, and a brief written by one, never spend from a `maxUsd` budget; set `maxTokens` to bound those.
- **A sub-agent stopped by main's budget stays stopped.** Your next message gives main a new budget, but a child that stopped on the old one is not woken; start a new one.
- **Esc does not stop background processes.** A dev server or watcher keeps running until you stop it in `/tasks` or the session ends.
