# run5: An allowed command never runs a file planted in the workspace

One item: `Fmy4xmddwhe`.

## 1. Problem

Windows only. `cmd.exe` looks for a program in the current folder before `PATH`.

- **An allowed command:** a `git.bat` in the workspace runs when the person allowed `spawn(git *)` and the agent runs
  `git status`. The agent can write that file itself: writes in the workspace are allowed.
- **An agent's own launcher (wider than the item):** a CLI installed by npm is a `.cmd` file that starts `node` by its bare
  name. In a cloned repository that holds a `node.exe`, opening an agent's session there runs it, with no agent and no
  question.
- Reproduced on Windows 11, 2026-12-27: `cmd /C git --version`, a nested `cmd /c`, `start`, `for /f` and an npm-style shim all
  ran the planted file. PowerShell did not. A program started without `cmd` is not affected: Rust's `Command` never looks in
  the current folder.

**Done means:** nothing Orrery starts takes a program from the current folder by its bare name: commands, background tasks,
tool servers, language servers, extensions, agents' launchers. A person's own shell stays as Windows made it. Linux and macOS
do not change.

## 2. Patterns found (checked 2026-12-27)

| Candidate | Fits | Does not |
|---|---|---|
| `NoDefaultCurrentDirectoryInExePath`, [documented by Microsoft](https://learn.microsoft.com/windows/win32/api/processenv/nf-processenv-needcurrentdirectoryforexepathw) and read by `cmd` | One variable, inherited by everything started below; [GitPython](https://redirect.github.com/gitpython-developers/GitPython/pull/1792/files) sets it around its launches | A bare `build` no longer finds `build.bat` in the folder |
| Look the program up ourselves and pass its full path | Exact | Cannot be done for a command line, or for what a script starts |
| Refuse to write program files in the workspace | - | Does nothing for a cloned file; breaks normal work |

In Orrery: `Env::NO_CURRENT_DIR_LOOKUP` exists, and only the Claude Code launcher uses it. Cursor had
[the same flaw](https://labs.cloudsecurityalliance.org/research/csa-research-note-cursor-gitexe-zeroday-20260715-csa-styled/) in 2026.

## 3. Impact

- Code: `orrery-platform` (`lib.rs`, `windows.rs`), `orrery-ext-api/src/proc.rs`, `orrery-broker/src/proc.rs`, `orrery-node/src/terminal/pty.rs`,
  `orrery-node/src/cmd/node.rs`, `orrery-transport/src/view.rs`, `orrery-platform/src/windows.rs`, the Claude Code launcher,
  `clients/app/src/extensions.rs`; `orrery-policy/src/engine.rs` (the rule a refusal suggests).
- People on Windows: a program in the folder needs its folder in the command, `.\build` instead of `build`; an allow rule
  such as `spawn(build *)` becomes `spawn(.\build *)`. The same for `!` lines.
- No data, no wire, no config change. No screen changes, so no mockup.
- Decision 0110 (only the platform crate asks which system it is on) holds: the lookup is `Shell::program_in`, the escape
  `Shell::BACKSLASH_ESCAPES`. The merger found both outside it.

## 4. Options

| | Solves | Fits | Speed | Security | Simple | Undo | Sum |
|---|---|---|---|---|---|---|---|
| A. Only in the broker (the item's own proposal) | 2 | 4 | 5 | 2 | 5 | 5 | 23 |
| B. In the shared `proc::command`, and again after an environment is cleared | 5 | 5 | 5 | 5 | 4 | 5 | 29 |
| C. A full path for each program | 2 | 2 | 3 | 3 | 1 | 3 | 14 |

## 5. Decision

**B.** Almost every launch in a workspace already goes through `proc::command` or `tokio_command`; the two that do not and can
reach a shim (views' programs, `detect`) move to it. What is started later through them is covered too.
We give up a bare `build` for a file in the folder, as Claude Code does.

## 6. Design

- `orrery_ext_api::proc::no_current_dir_lookup(&mut std::process::Command)` sets the variable where the platform has one.
- Called by `command`, `tokio_command` and `guest_env` (after its `env_clear`), and by the broker after its own
  `env_clear().envs(..)`, last, so an environment given with a call cannot lose it.
- `Pty::start` sets it when the program it found is a `.cmd` or `.bat` (`Os::needs_shell`): an agent's launcher. Not for a
  shell, so a person's `cmd` tab keeps finding `build.bat`.
- `Pty::start` looks the program up in the `PATH` the terminal gets (read again from the registry, without empty entries),
  then in the node's own; a bare name found in neither is refused. A path without its extension is completed first
  (`bin\agent` is `agent.cmd`). The terminal library would else start a file of that name
  in the node's own folder.
- The node is started without the variable (`env_remove` in `spawn_detached_env`): it would reach each person's shell. A
  person who set it for the whole machine keeps it: a terminal reads the registry again.
- `detect` (`clients/app/src/extensions.rs`) runs `claude.cmd --version` through `proc::command`: an app started from a
  cloned folder would run its `node.exe` when it lists the agents.
- `view.rs` starts views' programs through `tokio_command` instead of its own copy of "no console window".
- The model is told: `tool_note` for Windows says that a program in the folder needs `.\`.
- The Claude Code launcher drops its own copy.
- When it fails: `cmd` says `'build' is not recognized`; the note tells the model what to write.
- The rule Orrery suggests in a refusal is written as TOML takes it (`.\\build`), and without ` *` for a command with no arguments:
  the old text did not allow the command when pasted (found while building).

## 7. Shared patterns

`patterns.md`: "One way to start a program": `proc::command` / `tokio_command`; after `env_clear`, call
`no_current_dir_lookup`; a plain `Command` only for the node itself and for programs that are ours by full path.

## 8. Tasks

1. Tests first: broker (a planted program, inherited and given environment), `guest_env`, `Pty` (a shim, and a plain `cmd`),
   the detached start.
2. The function and its callers.
3. `tool_note`, docs, `patterns.md`.

One person's work: too small to split.

## 9. Targets

- Each new test fails before the change and passes after.
- A planted program never runs: through a line, a nested `cmd`, a given environment, an npm-style shim, in a terminal.
- `.\tool` still runs. A person's `cmd` tab still finds `tool`.
- Cost: one more variable per start, not measurable next to starting a process (about 10 ms or more on Windows).
- Tests remove the variable from what they start from: a shell may have it already, as Claude Code's does, and would hide a
  failure.

## 10. Way back

Undo the commit. Nothing is stored.

## Limits

- `PATH` itself may hold `.` or a folder of the workspace: that is the person's setting, and it is still searched.
- A line that unsets the variable, or an allowed script that starts a file by its path, runs what it names.
- A batch file that calls another file of the current folder by its bare name must call it with `.\` or `%~dp0`.
- A native agent (`claude.exe`, `codex.exe`) decides for the commands it starts itself.
- The window ACP opens for an agent's sign-in is a `cmd` with the variable set: `.\` is needed there too.
- `orrery node run` typed in a shell that has the variable gives it to its terminals.
- `where git` still lists the planted file first; it only prints.

## Changed by the review (B7)

- A launcher named by its path without `.cmd` skipped the protection.
- The rule a refusal suggests: a drive path needs `cmd: `; a quoted or escaped program is named whole (`"C:\Program *` allowed far
  more); a blank line, one that sets a variable first, a `*` in the program or a quote never closed gets no rule, and no value is in the hint.
- The broker sets the variable last; `ssh` (`clients/app/src/machines.rs`, `orrery-cli-core/src/cmd/machine.rs`) starts through
  the shared function too, for the commands its own config runs.
- A name only on the node's own `PATH` still opens.

## Attacked before building

A fresh agent read this design. Fixed above: the node inherited the variable from an agent that starts it; `detect` was
missed; the terminal looked programs up in the wrong `PATH`.
