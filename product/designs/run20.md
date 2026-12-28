# Run 20 · Long output keeps its exit code and its end, and the agent can read what was kept

Items: `Fmy4zg321dm` (bug, P1), `Fmy5o5t9gu3` (bug, P2). **Look at first:** `Ends` in `orrery-broker/src/proc.rs`, then `own output` in `orrery-policy/src/engine.rs`.

## 1. Problem

An agent runs a build or a test suite that prints a lot.

- **Past 1 MiB:** the broker closes the pipe, so the command can fail because of the cut, and `bash` answers "truncated" before it looks at the exit code. A failed run looks done.
- **A failure over the cap** (20,000 tokens, or a tenth of the window): the model gets its start only and no file is kept. Test summaries are at the end.
- **The kept file:** the cut says "read it with offset N", but when the state folder is not in the working folder no rule allows it, or Orrery's own folder is closed. The agent runs the command again.

**Done:** the real exit code, the start and the end reach the model whatever the size, and `read` and `grep` open the session's own kept output wherever it is, unless a rule denies it.

## 2. Patterns (searched 2026-12-28)

| Candidate | Fits | Not |
|---|---|---|
| Both ends, the middle dropped, by count: [syncable-cli](https://docs.rs/crate/syncable-cli/latest/source/src/agent/tools/shell.rs) | Bounded memory, summary kept | The middle is gone |
| The end only: [Vercel's course](https://vercel.com/academy/build-ai-agent-harness/tool-output-design) | Smallest | The first error of a build is at the start |
| All in a file and a preview: [an issue on Claude Code](https://claudeissues.com/issue/17944-bug-bash-max-output-length-ignored-after-v2-1-2-large-outputs-persisted-to-disk) | Nothing lost | Disk without a bound, a second writer beside the kernel's |

With what we have: the kernel's `output::cut` already keeps both ends of a success. **Choice:** both ends in the broker, and `cut` for failures too. A file of everything would change my mind if people ask for the middle of outputs over 1 MiB.

## 3. Impact

`orrery-broker` (`Child::wait`: every command of a tool or an extension), `orrery-ext-tools-builtin` (`bash`), `orrery-kernel` (`capped`), `orrery-policy` (one default), `orrery-harness` (names the folders). One optional field on `broker/spawn`; no config or data change.
Views run programs through `orrery-transport/src/view.rs`, which this does not touch. Decision 0119 §1 stays true ("the first and last parts and a line with the full output's path"); the default of the policy is new: **decision 0206, proposed**.

## 4. Options

| | Solves | Fits | Speed | Security | Simple | Undo | Sum |
|---|---|---|---|---|---|---|---|
| A. Both ends in the same bytes, a line between them | 5 | 5 | 5 | 5 | 5 | 5 | 30 |
| B. New `stdout_tail` fields on the wire and in the SDKs | 5 | 3 | 5 | 5 | 2 | 3 | 23 |
| Reading back: C. the engine allows the session's own two folders when no rule matched | 5 | 4 | 5 | 4 | 4 | 5 | 27 |
| D. copy kept output into the workspace | 4 | 2 | 4 | 2 | 3 | 3 | 18 |
| E. a tool of its own for kept output | 5 | 3 | 5 | 5 | 2 | 4 | 24 |

## 5. Decision

A and C, and **only `bash` asks for both ends** (`both_ends` on `SpawnRequest`): other callers (git, graders, skill scripts, extensions) read the output by machine, and a line in its middle or an exit 0 on a cut diff would mislead them. The
attack found this. We give up: the middle of an output over 1 MiB (as today, where all after the first MiB was lost), and up to 64 MiB is read instead of 1.

## 6. Design

- **`Ends`** (`proc.rs`): the first half of the ceiling, then a ring of the last half. Up to the ceiling nothing is lost. Past it the parts end and start at a line where one is near, with `[N bytes left out here]` between.
  Never more than the ceiling in all.
- **The pipe stays open** to 64 MiB. Past it the pipe is closed and the last line says so. A program that ignores a closed pipe runs to its time limit, as today.
- **A program left running holds the pipe:** past the ceiling the command's exit ends the read, half a second later. Under it, as today.
- **`bash`**: the exit code decides first. Cut and 0: `Truncated`. Cut and not 0: `Failed exit-N`. Both end with a line that says a part is missing, from the kept file too. No code and no timeout (a signal on Unix): a failure.
- **Kernel**: a failure over the cap goes through `keep` and `cut`, on its message.
- **Policy**: `PolicyEngine::set_own_output`, inside `outcome`, so `check` and `explain` agree: a **read** whose real path is in the session's folders passes the closed home and is allowed when no rule of the agent matched. The harness sets
  `output/<open session>`, `tasks/<open session>` and the folder this process logs tasks to, at the build and at each `/clear` and `/resume`. Links below the state folder are not followed when the folder is named, so one put in its place opens nothing.

## 7. Shared patterns

`output::cut` for every result over the cap, failures included. Nothing new.

## 8. Tasks

1. broker `Ends` and its tests. 2. `bash`. 3. kernel failures. 4. policy and harness. 5. docs (`use/tools.md`, `use/permissions.md`, `extend/`), decision 0206, `vision.md` row, changelog. All small, done in order by one hand.

## 9. Targets

| Check | Target |
|---|---|
| Past the ceiling, exit 1 | `exit-1`, first and last line both there |
| Past the ceiling, exit 0 | not a failure, last line there |
| Exactly the ceiling | every byte, not cut |
| Endless printer | ends by itself, at most the ceiling kept |
| Failure over the cap | its last line reaches the model, the whole is in the file |
| Own output outside the workspace, in a closed home | read allowed; write refused; another session's refused; a deny wins; `explain` says the same |
| Speed | 50 MiB of output: no slower than reading the pipe to nothing by more than 20% |

## 10. Way back

Each part reverts alone: `drain` in `proc.rs`, the order in `bash.rs`, the `Failed` branch in `capped`, the call of `set_own_output`.

## 11. The attack, and what stays

Three serious findings, all in the design now: machine readers of the output, a program holding the pipe, `/clear` and `/resume`. Known and written in the docs: `orrery permissions explain` knows no session; sub-agents without rules and extensions share the
session's output; the cut's own words "the whole output is in" stand beside `bash`'s line that a part is missing there. The TypeScript SDK has no `both_ends` yet: nobody asked.

## 12. Built

| Item | Files |
|---|---|
| `Fmy4zg321dm` | `orrery-broker/src/proc.rs` and `tests/proc.rs`, `orrery-ext-api/src/{broker,wire}.rs`, `orrery-ext-sdk/src/broker.rs`, `orrery-host-rpc/src/broker_bridge.rs`, `orrery-harness/src/broker.rs`, `orrery-skills/src/scripts.rs`, `orrery-ext-tools-builtin/src/bash.rs` and its tests, `orrery-kernel/src/{turn,output}.rs`, `orrery-harness/tests/context_plan.rs` |
| `Fmy5o5t9gu3` | `orrery-policy/src/{engine,home}.rs` and `tests/home.rs`, `orrery-agents/src/tasks.rs`, `orrery-harness/src/lib.rs`, `tests/end_to_end.rs` |
| Both | decision 0206 (proposed), `harness/docs/vision.md`, `harness/CHANGELOG.md`, `docs-site/use/{tools,permissions}.md`, `docs-site/extend/{context-and-memory,first-extension}.md` |

**On the real program** (Windows 11, fixture model, state folder outside the project): a command that prints 1.6 MB and exits 1 gives `exit-1`, its first line and its last; one of 208 KB too; `read` with an offset and `grep` open the kept file;
`sessions.db` beside it is refused. **Speed:** 50 MiB of output takes 0.47 to 0.82 s with both ends, 0.70 to 1.09 s kept whole (4 rounds, debug build).

## 13. Review

Three fresh reviewers. Fixed: on macOS and Linux the id of an ended command could still be signalled up to half a second later (two of them found it; not reproduced, no such machine here); a relative `--state-dir` told the agent a path it could not open;
six wrong or missing sentences in the docs, the decision and the changelog. Left: a failure of up to 64 MB is now written to disk whole, as a success already was.

**The merger (B12):** every harness, app, desktop and cloud suite, and the three Node suites that read `broker/spawn`; no failure from this run. macOS and Linux were not tried: a command ended by a signal is tested with a made-up status only.
