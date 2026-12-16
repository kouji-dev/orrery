# 0189 · Orrery installs its skill into the agents, and the desktop app offers it on first start

**Status.** accepted
**Date.** 2026-12-16
**Amends.** `orrery skills` (today `list` and `show`): it gains `install`, `update` and `uninstall`.


## Context

An agent only uses `orrery command` (decision 0188) if it knows the command exists. Each agent CLI reads skills
and an instructions file (`CLAUDE.md`, `AGENTS.md`) of its own.

## Decision

1. **`orrery skills install [--agent <name>]…`** writes Orrery's skill for every agent CLI found on the machine,
   or only those named. Always for the person, globally: never into a project.
2. **It also adds a short marked block** to each agent's user-level instructions file, between
   `<!-- orrery:start -->` and `<!-- orrery:end -->`: that the agent runs inside Orrery, `orrery command list`,
   and `orrery --help`. A few lines, since the file is read on every turn.
3. **The skill is short and points at the CLI** (`orrery --help`, `orrery command list`, the node's commands to
   look at and restart a node), so it does not go stale with each release.
4. **Install is repeatable.** It replaces its own block and its own skill, never a line outside the markers; a
   skill file the person changed is kept and said. `orrery skills uninstall` removes exactly what install wrote;
   `orrery skills update` writes the current text.
5. **Run by hand, the command asks** which agents (all found, or some) and to go on; `--yes` answers all and yes,
   and `--agent` names them without the question.
6. **The desktop app installs them itself, on its first start.** One dialog asks only for whom: all the agents
   found (the default) or the ones ticked. There is no project choice: it is global. Its button installs at once,
   with no further question; closing it installs nothing and is remembered.
7. **Settings installs them at any time.** A row per agent found says whether Orrery's skill is installed there,
   with Install, Update (when the text is older than this app's) and Remove; one button installs for all. It runs
   the same commands as §1 and §4, whatever was answered on first start.
8. **The answer is a key in `config.toml`** (the agents chosen, or off). A start whose key names an agent that has
   no skill yet installs it, so the file alone reproduces the flow (decision 0003).

## Consequences

- It writes into other tools' folders: each agent's place and format is a small adapter, and an agent with no
  skills gets the block only.
- The block is read by that agent everywhere, also outside Orrery: its text says to do nothing when
  `ORRERY_SESSION` is missing.
- A mockup for the dialog and the Settings rows before they are built (`design/desktop`).
- Settings shows an agent with no skill as not installed, not as an error; an agent the machine lacks is not listed.
- `reference/cli.md`, `reference/config-keys.md`, `docs-site/use/desktop.md` (the first start, Settings).

## Open questions

- An agent installed after the question: asked again, or installed silently because the key says "all".
