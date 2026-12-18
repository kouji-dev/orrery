---
title: What agents can do in the app
section: Automate
order: 5
---

# What agents can do in the app

An agent running in an Orrery session (Claude Code, Codex, GitHub Copilot, pi, Gemini CLI) can ask the app to do things: open a file beside it, show a page, add a review comment. It does that with `orrery command`, the same command you can type. What it may ask is what extensions chose to **expose**.

This is for [the desktop app](../use/desktop.md): the commands go to the app's window.

## Install the skill

An agent only uses `orrery command` if it knows it exists. **Orrery's skill** tells it: a short skill file and a few marked lines in the agent's own instructions file. The desktop app offers it on its first start, and Settings › Skill installs it at any time ([The desktop app](../use/desktop.md#orrerys-skill-in-your-agents)). From a terminal:

```bash
orrery skills status                # which agents are found, and where the skill stands
orrery skills install               # asks which agents; --yes for all, --agent claude for one
orrery skills update                # write the current text
orrery skills uninstall --yes       # remove exactly what install wrote
```

The answer is saved as `skills.install` in `config.toml` (`"all"`, `"off"` or a list of agents). It writes your user-level folders, never a project's. Each command is in the [CLI reference](../reference/cli.md).

## See what you can ask

From a terminal of an Orrery session:

```bash
orrery command list                          # every exposed action, with its description
orrery command show review.comment           # one in full: its input and what it returns
orrery command run review.comment --input '{"path":"src/a.ts","line":12}'
```

`run` prints the action's result as JSON. A refusal exits non-zero and says the fix on stderr: the codes are `2` for a usage mistake (a bad `--input`, no node, no session), `4` for a refusal by the app (no window, an unknown action, an input that does not fit, no answer in time) and `6` when the node cannot be reached. `--json` makes `list` and `show` print what the node answered, for a script.

## What Orrery's own extensions expose

| Extension | Actions |
|---|---|
| Files | `files.open`, `files.reveal-in-tree`, `files.list-open`, `files.close`, `files.save`, `files.new-file`, `files.new-folder`, `files.rename`, `files.delete`, `files.copy-path`, `files.reveal-in-file-manager`, `files.show-changes`, `files.show-preview`, `files.show-blame`, `files.show-history` |
| Changes | `changes.status`, `changes.diff`, `changes.stage`, `changes.unstage`, `changes.stage-all`, `changes.discard`, `changes.commit`, `changes.push`, `changes.pull`, `changes.fetch`, `changes.branches`, `changes.switch-branch`, `changes.create-branch`, `changes.stashes`, `changes.stash-save`, `changes.stash-apply`, `changes.stash-drop`, `changes.pull-request`, `changes.show` |
| Browser | `browser.open-page`, `browser.go`, `browser.back`, `browser.forward`, `browser.reload`, `browser.pages`, `browser.current`, `browser.close`, `browser.open-in-browser`, `browser.history` |
| Backlog | `backlog.list` (`state`: `todo`, `doing` or `done`; all when absent), `backlog.add` (`title`, optional `notes` and `tags`; answers its `id`), `backlog.edit` (`id`, then any of `title`, `notes`, `tags`; a field left out stays), `backlog.move` (`id`, `state`) |
| Search | `search.find` (`query`, optional `caseSensitive`, `wholeWord`, `regex`, `include` and `exclude` globs separated by commas; answers `{ tool, matches, capped }`, at most 500 lines), `search.open` (`path` as `search.find` gives it, optional `line`; opens it in Files) |
| Review | `review.list` (answers `{ files, more, comments }`: the files changed since the last commit with their line counts, and the comments queued for the session), `review.add` (`path` from the repository's top, `text`, optional `line`; answers how many are `queued`) |
| Orrery (the desktop app itself) | `orrery.feedback` (`kind`: `Bug report`, `Feature request` or `Other`; `message`, at most 5,000 characters; asks the person in the window every time, then sends; answers `{ sent: true }`: [When an agent sends feedback](../use/desktop.md#when-an-agent-sends-feedback)) |
| Worktrees | `worktrees.list` (answers `{ worktrees }`: each one's `path`, `branch`, `head`, `main`, `locked`, `prunable`, `bare`), `worktrees.open` (`path` as `worktrees.list` gives it; opens New agent with that folder filled in) |

`orrery command show <id>` gives each one's input and result. They act on the session that asks (its folder, its
repository, the pane beside it), and on the focused one when no session is named.

- **Some of them change or destroy things with no question asked:** `files.delete` (it wants `confirm: true`),
  `files.rename`, `changes.discard`, `changes.stash-drop`, `changes.commit`, `changes.push`. An agent in a session
  can already do the same with its shell; these add no new reach, and no new guard either.
- **Files and Changes stay inside the session's folder:** a path outside it is refused.
- **`changes.push`, `pull` and `fetch` give up after 30 seconds;** git may still finish in the background.
- **Changes runs git on the focused session's machine:** a call from a session on another machine is refused,
  saying to focus one there.
- **Files opens in the tab in front,** which may not be the asking session's tab.
- **Backlog tags** are lowercase, at most 8 a ticket and 24 characters each; anything else is refused with the fix.
  Moving a ticket to `doing` here starts no agent.
- **`search.find` only reads,** with ripgrep when it is installed, else `git grep` (a folder that is no repository
  is then refused, saying to install ripgrep); `capped: true` says to narrow the search. **`search.open` is refused** when Files is not
  installed or is closed.
- **`review.add` sends nothing:** the comment waits in Review's queue until the person presses Send (or OK in
  Feedback). It is a comment on a file or a line number, never checked against the diff, so it is never marked
  "moved". The older string command `review.comment` other views run is a different thing; there is no
  `review.send` and no discard.
- **`worktrees.open` starts no agent:** it opens New agent with the folder filled in, and only for a folder git lists
  as a worktree of the repository (not a bare one, not one whose folder is gone). Making, deleting, locking and
  pruning worktrees are not exposed: they stay the person's, in the view.
- **Review and Worktrees run git on the focused session's machine:** a call from a session on another machine is
  refused, saying to focus one there (`review.add` only writes the queue, so it is not).
- **`orrery.feedback` is the one that asks:** it sends data off the machine, so the window asks the person each time
  and sends only on their press. No answer in 20 seconds, no window ready, a second call while one waits, or feedback
  turned off: refused, nothing sent.

## Which session and which node

The call needs to know who is asking and which node holds the app. Orrery sets both in every terminal it starts:

| Variable | Is |
|---|---|
| `ORRERY_SESSION` | The session's id. Programs it starts inherit it, so an agent you type by hand in a session's shell has it. |
| `ORRERY_NODE_ID` | The id of the node that started the terminal. |

`--session <id>` overrides the first and `--node <id>` the second. With no `--node` and no `ORRERY_NODE_ID`, the call goes to the **default node**: `node.default` in `config.toml`, which the first node started writes. `orrery node list` shows the nodes and marks the default; `orrery node default <id>` names another.

Outside Orrery neither variable is set: pass `--session` and `--node`, or the call is refused with both ways to give them.

## For extension authors: expose an action

An action is exposed to `orrery command` only when you say so: `exposed = true` in its descriptor. Unexposed is the default; such an action still runs for extensions, menus and the palette, but `orrery command` answers that it does not exist.

```toml
[action.comment]
title       = "Comment on a line"
description = "Adds a review comment on one line of a file."
exposed     = true

[action.comment.input]
path = "string"
line = "number"
```

Write the `description` for a model: one sentence on what it does. The input is checked by the app before your handler runs, and a wrong call is refused with the field named. The whole descriptor is in [Views](../extend/views.md#described-commands) and the [manifest](../extend/manifest.md#a-described-action).

**Expose only what is safe to run unasked.** Nothing asks the person before an exposed action runs, there is no switch that turns it off and no log of the calls. An agent reads untrusted text (a web page, a file in a repository) that can tell it to run an action, and any other program in a session can run one too. `exposed` is the only guard, so it is yours to weigh: a read, an open or a draft is safe to expose; a delete, a send or a push is not.

## Limits

- **The app must be open** on this machine. With no window the call is refused at once, saying to open Orrery. Only this machine's node is reached.
- **Right after a start it can be early.** A window is reachable up to 1 second after it connects, and up to 15 seconds after the node restarts. A call in that time can be refused: run it again.
- **The session is a terminal id** shown in one of the window's tabs. One the app does not show is refused.
- **Time limits:** `list` and `show` wait up to 10 seconds, `run` up to 40. An action's handler has 30 seconds to answer.
- **Only exposed actions** are listed, shown and run. An action that exists but is not exposed answers as unknown.
- **No permission question, no switch, no log.** See the warning above. `orrery.feedback` alone asks, because it sends.
- **A stale `ORRERY_NODE_ID` is refused.** A terminal that outlives its node keeps the old id: its calls fail, saying so, until it is started again, or you pass `--node`.
- **One node per Orrery home.** Several nodes on one machine need one `ORRERY_HOME` each.
- **An action in code only** is not listed while its view is closed. Declare it in `orrery.toml` to have it always. A call to a declared action loads its view, which takes memory and a moment on the first call.
- **The variables choose a target and prove nothing:** any program in the terminal can read or change them.
- **An action is a contract with no version.** Changing its input breaks the agents and scripts that call it; they are refused naming the field.
- **The skill writes into other tools' folders,** with the limits listed under [`orrery skills install`](../reference/cli.md#extensions) in the CLI reference: your real home folder even when `ORRERY_HOME` is set, `CODEX_HOME` and the like ignored, Cursor not supported.
