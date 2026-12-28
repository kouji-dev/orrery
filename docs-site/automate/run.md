---
title: One-shot runs
section: Automate
order: 1
---

# One-shot runs: `run -p` and `--json`

`orrery run -p "<prompt>"` opens a session, takes one turn, prints the final text and exits. It is the form for scripts and CI.

```bash
orrery run -p "List the TODOs in src/ as a Markdown table"
```

- **stdout is the answer.** The session id, cost and a resume command go to stderr: `session <id> · $0.0008 · 823 tokens · resume: orrery --resume <id>`.
- **Nothing set up is an error**, not a prompt: a one-shot has nobody to ask. Set a provider first, or pass `--provider`.
- **Consent defaults to `never`**, so an `ask` rule is denied instead of hanging. Pass `--consent always` to allow every ask; when your rules name commands, the commands they do not name are still refused.
- If sub-agents were started, `run` stays open until each has reported and the main agent has answered.

## Go on until a command passes

```bash
orrery --budget 2 run -p "Fix the failing tests" --until "cargo test"
```

After each answer the command runs in the working folder. When it fails, the agent gets the end of its output and goes on. When it passes, the run ends with exit 0. After 10 failed tries it ends with exit 1; `--tries 3` changes the number.

stderr says each step, and stdout stays the last answer:

```text
try 1 of 10 · running `cargo test`
try 1 of 10 · `cargo test` failed (exit 101)
try 2 of 10 · running `cargo test`
try 2 of 10 · `cargo test` passed
```

- **Set a budget.** `--budget`, `maxUsd` and `maxTokens` hold for all tries together, sub-agents included. `--max-turns` and `wallClockMs` hold for each try.
- **Allow what the agent needs.** Nobody is there to answer, so a command the agent wants must have an `allow` rule in [your permissions](../use/permissions.md), or pass `--consent always`.
- **The command is yours**, so it needs no `allow`. A `deny` that matches it still refuses it, before the first request: exit 4. So does an `ask`, unless you pass `--consent always`.
- **It runs what the agent wrote.** An agent that may edit a test or a build script but may not run commands gets it run by your `--until`. Where that matters, run it all in a container.
- **Look at the tests that changed** before you trust a pass: `git diff -- tests`. The agent is told not to weaken what the command checks, and nothing proves that it did not.

### Limits

- A run that ends for another reason (a budget, a refusal, going in circles) ends everything with [its own code](#exit-codes), and the command does not run.
- The agent always works first, also when the command passes already.
- A check may take 30 minutes, or `[budget] toolTimeoutMs` when that is longer. After that it is stopped, and that counts as a failure. Twice in a row ends the run with exit 1.
- The agent gets the last 4,000 characters of the output, marked as a program's words and not yours.
- Only rules on `spawn(…)` are about it. `shell = "deny"` is about the agent's own shell.
- The command has no input to read from, and what it leaves running is stopped with it.
- It runs in `cmd` on Windows and `/bin/sh` elsewhere. On Windows a script in the folder needs its path: `.\check.cmd`.
- With `--json`, the frames say why each new try began. How the last check went is on stderr and in the exit code only.
- `--continue` carries on the session after Ctrl+C. Give `--until` again.
- Only `orrery run` has it, not a session. Without a price for the model, `--budget` cannot hold; the tries still do.

### With another agent, or your own rule

The same loop in a shell, for an agent without this flag or a check that needs more than one command:

```bash
tries=0
until cargo test > check.log 2>&1; do
  tries=$((tries + 1)); tail -n 60 check.log > end.log
  [ "$tries" -le 5 ] || { echo "still failing"; exit 1; }
  orrery --continue --budget 1 run -p "cargo test fails. Fix the cause, not the test. The end of its output is attached." --attach end.log || exit
done
git diff --stat -- tests
```

```powershell
$tries = 0
while ($true) {
  cargo test *> check.log
  if ($LASTEXITCODE -eq 0) { break }
  if (++$tries -gt 5) { "still failing"; exit 1 }
  Get-Content check.log -Tail 60 | Set-Content -Encoding utf8 end.log
  orrery --continue --budget 1 run -p "cargo test fails. Fix the cause, not the test. The end of its output is attached." --attach end.log
  if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
git diff --stat -- tests
```

Here the check comes first, and the budget is per try: five tries can cost five times as much. The output goes in a file: put on the command line, a `"` in it could become a flag. `--continue` starts from the latest session of the folder.

## An agent that goes in circles

When the same calls give the same results 3 times in a row, the agent is told to try something else. After 5 times the run ends with exit 6 and names the tool. This holds in a session too, where you just write again.

- `[tools] repeatLimit = 10` in `config.toml` allows more, `0` turns it off. `1` is refused: the first time is no repeat.
- A result that differs each time is not a repeat, so a test that prints its duration is never caught. Neither are two calls in turn, or the calls an agent over ACP makes itself.
- Waiting for something that does not change can be caught. Ask for one command that waits, or raise the limit.

## Attach files

![Attach a file to a one-shot run](../media/attach-files.mp4)

```bash
orrery run -p "What does this config do?" --attach ./orrery.toml --attach ./shot.png
```

A text file goes into the context inline, under its name. An image goes as an image when the model reads images, and is refused otherwise. Up to 5 MB a file, 10 MB in all.

## Machine-readable output

![Stream every event as JSON lines](../media/json-stream.mp4)

`--json` prints the raw AG-UI event stream on stdout, one JSON object per line. Logs never mix into it.

```bash
orrery --json run -p "hello"
```

```json
{"type":"RUN_STARTED","threadId":"default","runId":"01a0ba74-…","metadata":{"orrery":{"seq":1}}}
{"type":"TEXT_MESSAGE_START","messageId":"…","role":"assistant","metadata":{"orrery":{"seq":2}}}
{"type":"TEXT_MESSAGE_CONTENT","messageId":"…","delta":"hello","metadata":{"orrery":{"seq":3}}}
{"type":"TEXT_MESSAGE_END","messageId":"…","metadata":{"orrery":{"seq":4}}}
{"type":"RUN_FINISHED","threadId":"default","runId":"01a0ba74-…","result":{…},"usage":[…],"metadata":{"orrery":{"seq":5}}}
```

Tool calls arrive as `TOOL_CALL_*` events, and `RUN_FINISHED.result.micro_usd` is the cost. A failed turn ends in `RUN_ERROR` instead, never followed by `RUN_FINISHED` (see [the wire protocol](wire.md#how-a-run-ends)). `--json` never prompts; run without it to answer interactively.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | The turn completed. |
| 1 | Not done: the `--until` command never passed, or the run was closed or cancelled before it finished. |
| 2 | Usage error: a flag, an argument, a missing setup. |
| 3 | A budget was exceeded. |
| 4 | Denied by policy, with no fallback. |
| 5 | A provider needs a key or a sign-in. |
| 6 | The kernel or the transport failed, or the agent went in circles. |

A turn that did not finish its answer never exits 0:

- the stream closed before the model said it was done: retried, then failed as `connection`;
- the model hit its output limit (`max-tokens`) or declined (`refusal`): failed, with what was said kept in the session.

A tool call whose arguments were cut off does not run: the model gets a `bad-arguments` failure and is asked again.

## A conversation down a pipe

Without `run`, when stdin or stdout is not a terminal, `orrery` reads one line at a time. A line is a prompt, a `/command`, or the answer to a question a command asked:

```text
/model
{"intent":{"surface":"<the question's id>","value":{"choice":"ollama qwen3:4b"}}}
```

**Wait for `RUN_FINISHED` before sending the next line.** A branch takes one turn at a time, so a second prompt sent while the first runs is refused (`branch … is busy`). Closing stdin ends the session cleanly once every started run has finished.

## In CI

![Exit with code 4 when a call is denied](../media/ci-exit-codes.mp4)

```bash
orrery --provider "$PROVIDER" --max-turns 30 --budget 2 --consent never \
  --json run -p "Fix the failing test in tests/parse.rs" --until "cargo test" > events.jsonl
```

Exit 0 then means that the tests passed, not that the agent said so.

No paid model in your test suite? The fixture provider replays a recorded stream: `--provider fixture:<file.jsonl>`. Repeat the flag for several model passes, in order; the last repeats.
