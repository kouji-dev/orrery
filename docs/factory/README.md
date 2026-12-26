# The factory

What is left before each product can be deployed, and the loop that builds it and proves it.

| File | What it holds |
|---|---|
| [`tasks.json`](tasks.json) | Every task: why (with file and line), the fix, the files, the commands that prove it, what it waits for |
| `proof.json` | The last run of those commands, per task. Written by the gate, never by hand |
| [`owner.md`](owner.md) | What only the owner can do, in order |

```bash
pnpm factory                 # done, to do, waits, yours: per stage
pnpm factory next [stream]   # what can start now, as JSON
pnpm factory gate <id…>      # run a task's commands and record the result
pnpm factory ship [stage]    # exit 0 only when nothing that blocks the stage is left
```

## The loop

1. `pnpm factory next` says what can start.
2. The `factory` workflow (`.claude/workflows/factory.js`) gives each stream to one builder, on files of its own. A second
   agent then tries to prove the work wrong and fixes what it proves. In Claude Code: "run the factory workflow on
   `<tasks>`".
3. `pnpm factory gate <ids>` runs the tasks' commands, one at a time. A failure goes back to step 2 with its output.
4. Repeat until `pnpm factory ship <stage>` passes.

**Stages:** `harness` and `releases` (the CLI, the SDKs, the release scripts), `phone` (the web app installed on a phone),
`cloud-1` (free: the web app, the API, the relay and a person's own machines), `cloud-2` (sold: a Hetzner machine per
customer), `cloud-3` (the shared pool, billed by the minute).

## Rules

- A task is done when its commands pass. Nobody marks one done.
- A result holds for the content of the task's files. Edit one and the task is to do again.
- A new gap is a new task, with a command that fails today.
- An agent never deploys, publishes, pays or commits. Those are the owner's tasks.

## Limits

- A command proves what it checks and no more: a green stage is not a tested product. `phone`, `cloud-1` and `cloud-2` each
  end in an owner task on the real thing.
- The gate runs one command at a time, so a full stage takes as long as its tests. A command that runs for 30 minutes fails.
- The commands need bash (Git Bash on Windows). Some need Docker.
- Two facts cannot be looked up by a command (a test on a phone, a token checked by hand). They are dated lines in `owner.md`.
