# 0206 · A session reads its own kept output, and long output keeps both ends

**Status.** proposed · 2026-12-28
**Date.** 2026-12-28
**Amends.** [0119](0119-tool-output-capped-and-cleared.md) §1 (failures are kept and cut too; a command past 1 MiB is read on)

## Context

Orrery cuts a long result and tells the agent in which file the rest is. When the state folder is not inside the working folder (a node, `--state-dir`), no rule allows that file,
so the agent runs the command again. A failure over the cap kept its start only, and past 1 MiB a command lost its exit code.

## Decision

1. **A read of the session's own output is allowed when no rule decides:** `output/<session>` and `tasks/<session>` of the state folder, the closed folder of Orrery included.
   A `deny` or an `ask` that matches decides as always. Writing is not covered.
2. **Only the conversation that is open.** `/clear` and `/resume` move it. The logs of tasks stay readable where this process puts them.
3. **A sub-agent with rules of its own needs one that allows it.** One without reads what the agent reads.
4. **A failure over the cap is cut like a success:** its first and last parts, the whole in the file.
5. **`bash` keeps the first and the last part past the 1 MiB ceiling** and the command runs to its own exit code. It is read up to 64 MiB; then its pipe is closed.
   An extension asks for the same with `both_ends`; without it the output ends at the ceiling, as before.

## Consequences

- The agent reads again what it already saw, or was cut, and nothing else in the state folder. After `/clear` the task logs of this process's first session stay open to it.
- Rules that only allow some files, a managed file's too, no longer close this output: they need a `deny`.
- **Sub-agents and extensions share it.** A sub-agent of the session, and an extension's own reads that are checked as the agent, can read all the session printed, a key a command printed included.
  `deny = ["read(<state>/output/**)", "read(<state>/tasks/**)"]`, with the full path, closes it.
- `orrery permissions explain` has no session, so it does not know this default.
- The middle of an output over 1 MiB is still lost, in the kept file too, and the result says so.
- A command that prints between 1 and 64 MiB now runs to its end, or to its time limit. It used to be cut off at 1 MiB.
