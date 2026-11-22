---
title: The ADE's own extensions
section: Use
order: 6.55
---

# The ADE's own extensions

The features of the older desktop ADE come back to [the ADE](ade.md) as seven Workspace extensions ("Works with
every agent"): each is a view that runs on the machine of the agent you are looking at, asks only for what it
uses, and can be left out. None is installed by itself.

| Extension | Where | What you get | Asks for |
|---|---|---|---|
| `files` | Left of the agent, and a tab | The agent's folder as a tree; a file opened read-only, highlighted | read the agent's folders |
| `review` | A tab | The agent's diff a hunk at a time, a comment per hunk, sent to the agent | run `git` |
| `lsp` (its Editor) | A tab | A file of the agent's folder edited and saved, with your language server's diagnostics under it | read and write the agent's folders, run language servers |
| `git-graph` | A tab | Local branches, what each tracks, and the history of every branch as a graph | run `git` |
| `pull-requests` | A tab | The repository's open pull requests, their checks and review; one opened with its description | run `gh` |
| `search` | A tab | A text in every file of the folder, with the line of each match | run `rg`, else `git` |
| `worktrees` | A tab | The repository's worktrees; a new one for a new branch, and New agent opened in it | run `git` |

From a checkout of Orrery, install one with its folder, or link it while you change it:

```bash
orrery install harness/extensions/views/files
orrery ext dev harness/extensions/views/review     # reloads when you save
```

A view placed as a tab opens from the command list (`ctrl+space :`); move any of them with `[layout]` in
`config-ade.toml` ([The ADE](ade.md#config-adetoml)). A tab view works on the agent you looked at last, else the
first one.

## Keys

A view's keys work while its block has the focus; every other key stays the agent's.

| Extension | Keys |
|---|---|
| `files` | `↑` `↓` move, `→` `←` open and close a folder, `enter` opens a file in the File tab, `r` reads every open folder again. In the File tab: `r` reads the file again. |
| `review` | `n` `p` next and previous hunk (across files), `c` comment on this hunk (`enter` keeps it, `escape` drops the edit), `x` removes it, `s` sends every comment to the agent, `r` reads the diff again. |
| `editor` | Type a path and `enter` to open it; `ctrl+s` saves; `ctrl+o` opens another; `escape` goes back from the path. |
| `git-graph` | `r` reads again. |
| `pull-requests` | `↑` `↓` move, `enter` opens one, `escape` back to the list, `r` reads again. |
| `search` | Type and `enter`; `/` types a new search; `↑` `↓` move through the matches; `r` searches again. |
| `worktrees` | `↑` `↓` move, `enter` opens New agent in the selected worktree, `n` makes a worktree for a new branch, `r` reads again. |

## What each one shows

- **Files** reads one folder at a time, as you open it, and leaves `.git` out. A folder shows `▸` closed and `▾`
  open; a folder not read yet holds `…`, an empty one `(empty)`. Files the agent writes appear by themselves.
- **Review** compares the agent's folder with its last commit (`git diff HEAD`): staged and unstaged together.
  Files git does not track yet are listed under the hunk by name. `s` sends one message to the agent's terminal:
  every comment, grouped by file, each with its lines (`lines 12-19`, `deleted line 10`). The comments are kept
  if the send fails, and cleared once it is sent. Review writes no file.
- **Editor** shows `● modified` while an edit is unsaved. Before writing, it reads the file again: if it changed on
  disk since you opened it (the agent edited it too), nothing is written and it asks; `ctrl+s` again overwrites,
  `ctrl+o` reopens it. `ctrl+o` with an unsaved edit asks first too. A file that changes on disk while you have
  no edit reads again by itself.
- **Git graph** marks the checked-out branch `*` and shows `→ origin/main (ahead 1)`, or `(gone)` for an upstream
  that was deleted. The history is git's own graph lines: `*` a commit, `|` `/` `\` the branches between.
- **Pull requests** sums the checks up in a word and a glyph: `✗ 1 failing`, `● 2 running`, `✓ 5 passed`; an
  opened one lists each check (`✓ pass test`, `✗ fail lint`).
- **Search** ignores case and matches the text as typed (not a pattern), in tracked and untracked files, not the
  ignored ones. The header says which tool ran.
- **Worktrees** marks the main worktree `main`, a locked one `locked`, and one whose folder is gone `✗ folder
  gone`. A new worktree goes beside the main one, named after both: `shop` and `fix/login` make `shop-fix-login`.
  The branch name is checked before git runs.

Every state is a word or a shape as well as a colour, so all of it reads without colour.

## When something is missing

Each view says what went wrong and what to do, in its own block:

- **Not allowed**: the ADE's refusal as it is, naming the `[requires]` entry and the consent to accept again.
- **No agent open**: "Open an agent to …".
- **Not a git repository**, **no commit yet**: said, with the command that fixes it.
- **`gh` missing or signed out** (Pull requests): the install page, then `gh auth login`.
- **`rg` missing** (Search): it uses `git grep` instead; outside a git repository it says to install ripgrep.
- **The machine dropped**: "Check that the machine is connected, then press r."

## Limits

- **Not in the release list yet.** They install from a checkout's folder; `orrery install files` by id comes with
  a release that ships them.
- **Sending a review asks you first.** The ADE shows which extension, which agent and the text, and types
  nothing until you press Send; "Always for review" holds until you close the ADE. Cancel keeps your comments.
- **Worktrees opens New agent with the folder filled in**; you still press Start.
- **Review shows one hunk at a time**, which fits a 40-column tab; the whole file's diff is not drawn at once. A
  binary file has no lines to show. A comment is on a hunk, not a line. Files not tracked by git are named but not
  diffed: `git add -N <file>` puts them in the diff.
- **A sent review is typed into the agent's terminal** as one message, each comment on one line: a long review is
  one long paste.
- **The Editor is part of `lsp`** (one extension per product): installing it also gives Orrery's own agent hover,
  definitions, references and diagnostics as tools, and it is listed in both groups. Diagnostics show after each
  read and save; with no language server for the file's language, the line under the editor says so and what to
  install. It edits files that exist; it does not make new ones.
- **The editor's check and its write are two calls**: a change landing between them is overwritten.
- **Files and the editor show text only**: a file with a NUL in its first 8000 characters is called binary. A
  large file is read whole, in one call (2 s at most).
- **Files opens in its own File tab, not in the editor**, and a search match opens nothing yet: one extension
  cannot open another's tab.
- **Git graph reads the last 200 commits** of every branch, once; `r` reads again. Long subjects wrap at 40
  columns.
- **Pull requests lists 30 open ones** of the repository `gh` finds for the folder, and opens nothing in a browser.
- **Search keeps the first 500 matches** and says the rest was cut; a line is cut at 300 characters by ripgrep.
  No regular expressions, no replace.
- **Worktrees makes a new branch** from the current one, beside the main worktree; it does not remove a worktree
  (`git worktree remove`).
- **Every read is a round trip** to the agent's machine; a tab view reads when its agent's folder changes or on
  `r`, Files and the editor also when a file changes.
