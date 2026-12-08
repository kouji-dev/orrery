# 0176 · Imports from other apps are sources of one import; cmux is the second

**Status.** accepted · 2026-12-08 (the boards `design/desktop/desktop.dc.html` › Settings · Migrations, Coming from
cmux and its states, asked to be built)
**Date.** 2026-12-08
**Amends.** decision [0159](0159-the-ade-brings-over-the-old-ades-projects-and-agents.md) (`orrery ade import` gains
`--source`; `[migration]` gains a key per source); decision [0167](0167-tabs-hold-panes-and-a-session-runs-open-or-not.md)
§4 (an import may write a `[[tabs]]` group).

## Context

- Decision 0159 brought the old ADE's projects and agents over, once, on a yes. People also come from other
  terminal multiplexers built for agents; cmux (macOS) is the first one drawn on the boards, tmux and herdr later.
- cmux saves its windows to `~/Library/Application Support/cmux/session-<bundle id>.json` (JSON, `version = 1`):
  workspaces, each with a directory, a split layout and panels (terminals, browsers, previews); a terminal may
  record the agent running in it (`kind`, `sessionId`) once `cmux hooks setup` has run.

## Decision

1. **One import, several sources.** Each app Orrery brings work from is a *source* with an id: `old-ade` (0159) and
   `cmux`. `orrery ade import --source <id>` (default `old-ade`, unchanged) reads it; `--from <file>` names its
   file; `--check`, `--skip` and `--json` mean what they mean in 0159.
2. **Each source has its answer in the file:** `[migration] <id> = "imported" | "skipped"` (`old-ade`, `cmux`).
   Unset and found: the first start asks. Writing the key by hand does the same (0003).
3. **What a source reports** (`--check --json`): the keys of 0159's answer (`found`, `file`, `projects`, `agents`,
   `skipped`, `imported`, `migration`, `old.projects`, `old.agents`, `old.skipped`), plus `source`, `state`
   (`found`, `none`, `os`, `unreadable`, `format`), `problem` (what is wrong and what to do), `version`, `savedAt`,
   and `behind` (what stays). A problem is an answer, never a crash; an import refuses it with the fix.
4. **cmux's mapping.** A workspace is a folder, named by its title, else its process title, else its directory's
   last part (made unique); its cmux group shows as a prefix. A terminal is a session in its directory and branch:
   its recorded agent's `kind` is the launcher's id (the same word: `claude`, `codex`, `gemini`, `pi`, `amp`…), its
   `sessionId` the session's `session` (Continue resumes it); no agent recorded is a plain shell. A workspace split
   into two or three terminal panes, one way, opens as one tab of those panes (`[[tabs]]`, `split = "row" |
   "column"`). Browser tabs, markdown and file previews stay behind and are counted.
5. **A second run brings only what is new.** A cmux terminal is known by its conversation, else by its directory,
   agent and name (or that name made unique); each session there matches one terminal at most.
6. **The desktop lists the sources** (`orrery.migrationSources`): one row each with its state and a line ("3
   workspaces, 7 terminals found · last saved 2 h ago", "Imported · 2 new since", "Not found on this computer",
   "macOS only"), whether Import… is on and why not, and whether the first start asks.

## Consequences

- `orrery-config` (`[migration] cmux`), `orrery-cli-core` (`--source`, the cmux reader), the app's host
  (`migrationSources`, `source` on `migrationPreview` and `migrationImport`), the desktop's Settings › Migrations
  and import dialog.
- Docs: `reference/cli.md`, `reference/config-keys.md`, the desktop's page.
- **Limits.**
  - cmux runs on macOS only: elsewhere the row says so and Import… is off. `--from` reads a file copied from a Mac on
    any system.
  - Only `version = 1` is read; a newer file is refused with "update Orrery", naming the file.
  - The file is only read, while cmux may be writing it: what cmux had not saved yet is not seen.
  - Split sizes are not kept: `[[tabs]]` has no sizes, so a group opens at even sizes. More than three panes, or a
    split both ways, comes as separate sessions with no group.
  - A terminal whose folder is gone stays behind and is named. Scrollback and running processes do not come: the
    sessions arrive stopped.
  - An agent's conversation comes only when cmux recorded it (after `cmux hooks setup`); otherwise the agent opens
    fresh, or, with no agent recorded, a shell.
  - The terminal ADE's lists (what `orrery ade import --source cmux` writes) know an agent by its folder and need an
    agent: there, shells stay out and two terminals in one folder are one. The desktop's import brings both.
  - The `imported` answer holds no date: the row says "Imported", not when.
  - A group written while the desktop runs shows once it reads `[[tabs]]` again; its next save of its own tabs
    replaces the list.
- **Drawbacks.** Every Settings › Migrations open runs `orrery ade import --source cmux --check` (a process, a file
  read); the old ADE's answer is kept for the session.

## Open questions

- tmux and herdr: drawn as later, no flow yet.
- Whether `[[tabs]]` should keep split sizes.
