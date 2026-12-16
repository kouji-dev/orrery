# 0162 · A saved agent opens and is removed from a view; a launcher names its icon

**Status.** accepted · 2026-11-29 (the user, in session, on the Projects boards: "we should have run, resume
actions! but also remove", "display the icon of claude/agent instead of text", "the icon should be realistic
corresponding to its colors", then "okey perfect! now work on this!")
**Date.** 2026-11-29
**Amended by.** decision [0185](0185-the-projects-panel-and-the-cost-view-are-removed.md): the Projects panel is removed.
**Amends.** decision [0159](0159-the-ade-brings-over-the-old-ades-projects-and-agents.md) §6 (a saved agent no
longer opens only through New agent) and §8 (what the Projects panel does); decision
[0148](0148-every-agent-cli-comes-from-an-extension.md) (a launcher gains `glyph` and `color`)

## Context

- Decision 0159 §6 made opening a saved agent two steps: Enter in the Projects panel opened New agent filled in,
  Start opened the tab. It gave no way to start the same agent with a new session, and none to take an agent out
  of the list but editing `config-ade.toml`.
- The person who saved an agent has already said which CLI runs in which folder. Asking again in New agent adds a
  step and no consent.
- A side panel is 32 cells wide: the CLI's name after the agent's took the room the agent's name needs.

## Decision

1. **`agent.open saved:<name> [new]`** is a command of the ADE a view runs (`run("agent.open", ["saved:<name>"])`).
   It opens the saved agent's tab at once, on this computer, in its saved folder, shows it and gives it the keys.
   - With a session and a launcher that has `resume`, the session goes on (0159 §5). The answer says so:
     `{ resumed: true | false }`.
   - `new` starts a new session in the same folder: the launcher's `command` and `args`, no `resume`.
   - Refused, with the fix: no such saved agent, its folder is gone, its launcher is not on this computer.
2. **`saved.remove agent <name>`** and **`saved.remove project <name>`** take the entry out of `config-ade.toml`
   (the workspace's file first, then the person's: the one that holds it), and every view's state is sent again.
   The agent's folder, its CLI's own session and an open tab are not touched. A project's agents stay, and show
   under "No project".
3. **`new-agent saved:<name>`** (0159 §6) stays: New agent filled in, for another folder or another machine.
4. **The session id still never reaches a view** (0159 §7): the host puts it in the arguments.
5. **A launcher names its icon:** `[[provides.launchers]] glyph = "✻"` (one character, the nearest to its logo) and
   `color = "#d97757"` (its brand's, `#rrggbb`), both optional. A saved agent's state gains
   `icon: { glyph, color? }` from its launcher; a launcher with no `glyph` gives the first letter of its title, and
   a launcher that is not installed gives none (the view shows the first letter of its id).
6. **The Projects panel** (0159 §8): an agent's row is its icon then its name. The selected row shows its actions
   on the row under it: **Resume** (`enter`) when it has a session, **Run** (`n`; `enter` with no session), **Remove**
   (`x`), which asks first (`y` / `n`). An agent whose folder is gone has Remove only; a project has Remove only,
   and `enter` folds it. A click on a row selects it.

## Consequences

- `harness/clients/app` (the two commands, `orrery.savedRemove`, the icon in `savedAgents`), `orrery-config`
  (`ade::remove_agent`, `ade::remove_project`), `orrery-ext-api` (`glyph`, `color` and their checks),
  `@getorrery/app` (`SavedAgent.icon`, `Row`'s `glyphColor`), the Projects extension, Orrery's five launchers.
- Docs: `use/ade-extensions.md` (Projects), `extend/launchers.md`, `extend/manifest.md`, `extend/views.md`.
  Mockups: `design/ade-terminal`, part `projects`.
- **Limits.**
  - **A view opens a saved agent, and removes one, without the person**, as it can already run any command of the
    ADE. What it can start is only what the person saved (their launcher, their folder), nothing is typed into it
    (that stays `agent.send`, which asks), and its tab shows at once. A removal is a few lines of
    `config-ade.toml`; nothing keeps a copy.
  - **On this computer only**, in the saved folder: another machine or folder is New agent's.
  - **An agent already open opens again** in a second tab: a tab does not know which saved agent it is. Two tabs
    resuming one session is the CLI's to refuse.
  - **Opening takes as long as finding the launchers** (each `detect`, 2 seconds at most), as New agent does.
  - **The icon is a character**: a terminal draws no picture. Its colour goes without colour (`NO_COLOR`) and when
    the agent's folder is gone (dimmed). The window draws the same character, not the logo.
  - **The exact colour is the ADE's own work in a terminal.** Native Shell draws any text colour as the theme's
    accent of its hue (Claude's orange as the amber). The ADE's last colour pass (`tui::graphite`, true colour
    only) gives a launcher's glyph its own colour where it stands in an accent. With fewer colours it keeps the
    accent; and a launcher that picks a glyph the ADE itself draws in an accent (a status mark such as `◆`)
    colours that one too.
  - **The panel's keys row writes enter as `↵`**: the panel is 28 cells wide by default, and the words do not fit.
  - **An older Orrery refuses a launcher that names `glyph` or `color`** (a manifest's unknown key): such a
    launcher needs the release that has this decision.
  - **No mark says an agent has a session**: Resume is offered when it has one.
  - `config-ade.toml` edited by hand while the ADE runs is read when the ADE opens, not before.

## Open questions

- The logo itself in the window (`orrery --ade --window`), from a file the launcher's extension ships.
- Going to the tab of an agent that is already open, once a tab knows which saved agent it is.
