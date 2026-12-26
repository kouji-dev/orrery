# 0159 · The ADE brings over the old ADE's projects and agents, once, on a yes

**Status.** accepted · 2026-11-23 (the user, in session: ask on first run; a Projects panel; projects, agents and
their Claude sessions)
**Date.** 2026-11-23
**Amended by.** decision [0185](0185-the-projects-panel-and-the-cost-view-are-removed.md): the Projects panel is removed.
**Amends.** decision [0146](0146-the-app-shell-tabs-layout-keys-machines.md) (`config-ade.toml` gains `[[projects]]`,
`[[agents]]` and `[migration]`); decision [0148](0148-every-agent-cli-comes-from-an-extension.md) and
[0151](0151-view-calls-and-agent-state.md) (a launcher says how its CLI resumes a session); decision
[0143](0143-the-client-runtime-getorrery-app.md) (the state a view reads gains the saved projects and agents)

> **Amended by decision [0162](0162-a-saved-agent-opens-from-a-view.md):** §6 and §8. A view also opens a saved
> agent's tab at once (`agent.open saved:<name>`) and takes one out of the list (`saved.remove`); the Projects
> panel shows Resume, Run and Remove, and each agent's CLI's icon.

## Context

- Platform [0040](../../../docs/decisions/0040-the-ade-is-the-orrery-app.md) froze `kouji-dev/orrery-ade`; its
  people move to `orrery --ade`. Nothing said what happens to what they have there.
- The old ADE keeps it in one SQLite file, `orrery.db`, in its data folder (`com.kouji.orrery`): `projects` (name,
  path) and `agents` (name, tool, branch, worktree, session id, project). On the machine this was checked on:
  22 projects, 71 agents, 69 of them with a Claude Code session that `claude --resume <id>` reopens.
- The new ADE had no saved projects or agents: a tab is a terminal on the node, and New agent asks for a CLI and a
  folder each time. A launcher could not resume (0151: "sessions and resume come later").

## Decision

1. **The first run asks, once.** When `orrery --ade` starts, finds the old ADE's `orrery.db` and `[migration]
   old-ade` is not set, it asks before anything else: how many projects and agents it found, **Bring them over**
   or **Not now**. Yes imports and writes `[migration] old-ade = "imported"`; no writes `"skipped"`. It never asks
   again, and never when the file is not there.
2. **The same from a shell:** `orrery ade import` (`--check` counts and changes nothing, `--from <file>` names the
   database, `--skip` records the no, `--json`). Running it again brings over what is new and keeps what is there.
3. **The old database is only read**, read-only, never written, moved or deleted. The old ADE keeps working.
4. **What comes over is configuration**, in the person's `config-ade.toml`, and writing it by hand does the same
   ([0003](0003-config-is-the-setup.md)):

   ```toml
   [migration]
   old-ade = "imported"            # or "skipped"

   [[projects]]
   name = "shop"
   path = "C:\\Users\\me\\projects\\shop"

   [[agents]]
   name = "checkout-fix"           # unique; a second one of the same name gets `-2`
   project = "shop"                # a [[projects]] name; may be left out
   launcher = "claude"             # a launcher's id
   folder = "C:\\Users\\me\\worktrees\\checkout-fix"
   branch = "feat/checkout-fix"    # shown, not used
   session = "0b6c…"               # resumed through the launcher's `resume`; may be left out
   ```

   The old `tool` is the launcher's id (`claude`, `codex`, `gemini`, `pi`, `orrery`; any other as it is). An agent
   whose folder is gone is not brought over and is named in what the import says. Tickets, comments, models,
   efforts and the old ADE's own extensions stay behind.
5. **A launcher says how its CLI resumes:** `[[provides.launchers]] resume = ["--resume", "{session}"]`, arguments
   added after `args` when a saved agent with a `session` is opened; `{session}` must be in it. Claude Code's has
   it. A launcher without `resume` opens the agent fresh in its folder, and says so.
6. **Opening a saved agent is the person's act, in New agent.** `run("new-agent", ["saved:<name>"])` opens New
   agent filled in with that agent (its launcher, its folder, "resumes its session"); Start opens the tab. A view
   never opens a terminal by itself ([0145](0145-the-node-hosts-terminals.md) §3, 0148 §3).
7. **A view reads them:** the state of `@getorrery/app` gains `projects` (`{ name, path }`) and `savedAgents`
   (`{ name, project?, launcher, folder, branch?, session: boolean, missing: boolean }`; `missing`: its folder is
   not there now). The session id itself is not given to a view.
8. **They show in a Projects panel**, a Workspace extension that comes with Orrery (`projects`, on the left): each
   project with its agents; Enter on an agent is §6. It is hidden or removed like any view.

## Consequences

- `orrery-ext-api` (`resume`), `orrery-config` (`[[projects]]`, `[[agents]]`, `[migration]`), `orrery-cli-core`
  (`orrery ade import`, the reader), the app (the first run's question, the state, New agent filled in), the SDK's
  types, a new extension `harness/extensions/views/projects`, the Claude Code launcher.
- Docs: `use/ade.md` (Coming from the old ADE), `reference/cli.md`, `reference/config-keys.md`,
  `extend/launchers.md` (`resume`), `extend/views.md` (the state), `use/ade-extensions.md` (Projects). Mockups: the
  first run's question and the Projects panel on `design/ade-terminal`.
- **Limits.**
  - Only where the old ADE kept its data: `%APPDATA%\com.kouji.orrery` on Windows, `~/Library/Application
    Support/com.kouji.orrery` on macOS, `~/.local/share/com.kouji.orrery` on Linux. Another place: `--from`.
  - The old database is read while the old ADE may be running: what it had not written yet is not seen; run the
    import again later.
  - A session resumes only while the CLI still has it (Claude Code keeps its own); a session gone there opens as
    the CLI says, usually fresh.
  - An agent on a CLI with no launcher installed is listed and cannot be opened until its launcher is.
  - Names are made unique at import; renaming one by hand is safe, the next import adds the old name again.
  - Nothing is synced back: a project or agent made in the old ADE later comes over on the next `orrery ade
    import`, never by itself.
- Tests never read a person's old ADE: the sandbox sets the data folder's variable (`APPDATA`, `HOME`) to its own.

## Open questions

- Tickets and their comments (a later import, if the ADE gets tickets).
- Models and efforts per agent (a launcher's arguments, when launchers take them).
