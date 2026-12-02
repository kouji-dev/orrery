# Plan 55 · Coming from the old ADE: projects, agents and sessions

**Status.** Written and built 2026-11-23: M1–M4 done; `conpty/ade.py` 57/57 on Windows (10 of them this plan's). Not tried on macOS or Linux.
**Goal.** A person of the old ADE starts `orrery --ade`, says yes once, and finds their projects and agents in a
Projects panel; Enter on one opens it in its folder, resuming its Claude Code session.
**Covers.** Decision [0159](../decisions/0159-the-ade-brings-over-the-old-ades-projects-and-agents.md), on 0003,
0143, 0145, 0146, 0148, 0151, 0158.

The contracts are the decision's: the config keys (§4), `resume` (§5), `run("new-agent", ["saved:<name>"])` (§6),
the state (§7). A stream codes against them, not against another stream's code.

## Steps

### M1 · Config, the import, `resume` (owner: `orrery-ext-api`, `orrery-config`, `orrery-cli-core`, the Claude Code launcher's manifest)

- [x] M1.1 `[[provides.launchers]] resume`: parsed, `{session}` required, refused with the fix; Claude Code's
  manifest has `resume = ["--resume", "{session}"]`.
- [x] M1.2 `config-ade.toml`: `[[projects]]`, `[[agents]]`, `[migration] old-ade`; read, written (the person's
  file), names made unique.
- [x] M1.3 `orrery ade import [--check] [--from <file>] [--skip] [--json]`: finds the old `orrery.db` per OS, reads
  it read-only, maps `tool` to a launcher id, skips agents whose folder is gone and names them, writes the config,
  is safe to run twice. Refusals say the fix (no database, not a database, config not writable).
- [x] M1.4 Tests with a database made in the test (projects, agents, a gone folder, a duplicate name, no session),
  and the file alone reproducing the import. Docs: `reference/cli.md`, `reference/config-keys.md`,
  `extend/launchers.md`.

### M2 · The app: the first run's question, the state, New agent filled in (owner: `harness/clients/app`, `harness/clients/app-sdk-ts`, `design/ade-terminal`)

- [x] M2.1 Mockups first: the first run's question (120 and 80 columns, no colour) and New agent filled in with a
  saved agent, on `design/ade-terminal/ade-terminal.dc.html`.
- [x] M2.2 The host asks the harness (`orrery ade import --check --json`) at start; the shell shows the question
  before New agent; **Bring them over** runs the import and says what came, **Not now** records the no.
- [x] M2.3 The state a view reads has `projects` and `savedAgents` (decision §7), again after an import.
- [x] M2.4 `run("new-agent", ["saved:<name>"])` opens New agent filled in; Start opens the tab with the launcher's
  `args` then its `resume`; a missing folder or launcher says what to do.
- [x] M2.5 Headless tests; the SDK's types; `docs-site/use/ade.md` (Coming from the old ADE), `extend/views.md`.

### M3 · The Projects panel (owner: `harness/extensions/views/projects` (new))

- [x] M3.1 The mockup of the panel is M2.1's board; the view draws it with `@getorrery/app/ui` (decision 0158):
  projects, their agents under them, the ones with no project last; a missing folder dimmed; empty says how to
  import.
- [x] M3.2 Keys: up and down, Enter opens (decision §6), `/` filters. Its tests; `orrery.toml` with its listing.
- [x] M3.3 It comes with Orrery (staged with the other views); `docs-site/use/ade-extensions.md`.

### M4 · End to end (the main session, one runner at a time)

- [x] M4.1 Every crate's tests, the view's tests, the typecheck, the docs build.
- [x] M4.2 `conpty/ade.py`: the sandbox has its own data folder; with an old database there, the first run asks,
  yes imports, the Projects panel lists the agent, Enter then Start opens it with the launcher's `resume`;
  `orrery ade import --json` from a shell does the same. Every other scenario never sees the question.

### M5 · Actions in the Projects panel (decision 0162; drawn, confirmed and built 2026-11-29)

- [x] M5.1 The selected agent shows its actions on the row under it: Resume (`enter`), Run (`n`: a new session in
  the same folder), Remove (`x`, after a yes; the folder and the session are kept). Boards: `design/ade-terminal`,
  page "Agents and tabs", part `projects`.
  An agent's row starts with its CLI's icon in place of the CLI's name (a launcher names its own glyph, a new
  field of `[[provides.launchers]]`; with none, the first letter of its title), and no `↻`: the actions say
  whether there is a session.
- [x] M5.2 Resume and Run open the tab at once, without New agent (`agent.open saved:<name> [new]`, decision 0162).
- [x] M5.3 Remove writes `config-ade.toml` (`saved.remove`: the `[[agents]]` entry; a project's, its agents then under
  No project).

## Risks

- **A person's real data in a test.** The sandbox must own the data folder's variable before any scenario runs.
- **A locked or half-written database** (the old ADE running): read-only, and a failed read says to try again.
- **71 agents in one panel:** the list scrolls and filters; projects fold.
- **Two streams on the launcher's shape:** `resume` is in the decision; M1 owns the manifest, M2 only reads it.
